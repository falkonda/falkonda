/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `scene/image.h`, `scene/image.cpp`, `scene/image_loader.h`, `scene/image_oiio.cpp`, `scene/image_sky.cpp` and
//! of the part of `scene/image_cache.cpp` that loads whole pictures. Left out: volumes, and loading single tiles of
//! prepared files on demand (the "texture cache").
//!
//! An image is held by those who use it ([`ImageHandle`]) and by the [`ImageManager`]; when the manager is the only one
//! left, the image goes with the next update.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use render_kernel::types_image::*;
use render_math::half::Half;
use render_math::*;

use super::devicescene::{DeviceImage, DeviceScene};
use super::scene::{SceneError, SceneParams};
use crate::graph::UString;
use crate::sky::{SKY_multiple_scattering_precompute_texture, SKY_single_scattering_precompute_texture};
use crate::util::colorspace::{ColorSpaceConfig, U_COLORSPACE_SCENE_LINEAR};
use crate::util::image::{ImageNumber, util_image_resize_pixels};
use crate::util::image_io::ImageError;
use crate::util::image_metadata::{ImageMetaData, ImagePixels};
use crate::util::path::{path_dirname, path_filename};
use crate::util::task::parallel_map;

/// Image Parameters
#[derive(Clone, Debug, PartialEq)]
pub struct ImageParams {
    pub animated: bool,
    pub interpolation: InterpolationType,
    pub extension_s: ExtensionType,
    pub extension_t: ExtensionType,
    pub alpha_type: ImageAlphaType,
    pub colorspace: UString,
    pub frame: f32,
}

impl Default for ImageParams {
    fn default() -> Self {
        ImageParams {
            animated: false,
            interpolation: INTERPOLATION_LINEAR,
            extension_s: EXTENSION_CLIP,
            extension_t: EXTENSION_CLIP,
            alpha_type: IMAGE_ALPHA_AUTO,
            colorspace: U_COLORSPACE_SCENE_LINEAR.into(),
            frame: 0.0,
        }
    }
}

/// A file that is only in memory. Wherever the name of an image file is asked for, `name` can stand, as long as this lives.
/// (Not in the original, where Blender has loaders of its own for such images.)
#[derive(Debug)]
pub struct MemoryFile {
    name: String,
}

type MemoryFiles = Mutex<BTreeMap<String, Arc<Vec<u8>>>>;

static MEMORY_FILES: MemoryFiles = Mutex::new(BTreeMap::new());

fn memory_files() -> MutexGuard<'static, BTreeMap<String, Arc<Vec<u8>>>> {
    MEMORY_FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl MemoryFile {
    pub fn new(bytes: Vec<u8>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        /* No path can have a zero in it, so it is never a real file. */
        let name = format!("memory\0{}", NEXT.fetch_add(1, Ordering::Relaxed));
        memory_files().insert(name.clone(), Arc::new(bytes));
        MemoryFile { name }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for MemoryFile {
    fn drop(&mut self) {
        memory_files().remove(&self.name);
    }
}

/// Where the pixels come from.
#[derive(Clone, Debug, PartialEq)]
pub enum ImageLoader {
    /// `OIIOImageLoader`: a file.
    File(UString),
    /// `SkyLoader`: light of the sky, computed.
    Sky(SkyLoader),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyLoader {
    pub multiple_scattering: bool,
    pub sun_elevation: f32,
    pub altitude: f32,
    pub air_density: f32,
    pub aerosol_density: f32,
    pub ozone_density: f32,
}

impl SkyLoader {
    fn load_metadata(&self, metadata: &mut ImageMetaData) {
        metadata.width = 512;
        metadata.height = 256;
        metadata.channels = 3;
        metadata.type_ = IMAGE_DATA_TYPE_FLOAT4;
        metadata.is_compressible_as_srgb = false;
    }

    fn load_pixels(&self, metadata: &ImageMetaData) -> ImagePixels {
        /* Precompute Sky LUT */
        let (width, height, channels) = (metadata.width, metadata.height, metadata.channels);
        let mut pixels = vec![0.0; width * height * channels];
        let precompute = if self.multiple_scattering {
            SKY_multiple_scattering_precompute_texture
        } else {
            SKY_single_scattering_precompute_texture
        };
        precompute(
            &mut pixels,
            channels,
            width,
            height,
            self.sun_elevation,
            self.altitude,
            self.air_density,
            self.aerosol_density,
            self.ozone_density,
        );
        ImagePixels::Float(metadata.conform_pixels(&pixels, false))
    }
}

impl ImageLoader {
    /// Name for messages.
    pub fn name(&self) -> &str {
        match self {
            ImageLoader::File(path) => path_filename(path),
            ImageLoader::Sky(_) => "sky_multiple_scattering",
        }
    }
}

/// Representation of single image texture in the image manager.
#[derive(Debug)]
pub struct ImageSingle {
    /// Index into ImageManager::images and DeviceScene::image_textures.
    pub image_texture_id: i32,
    pub params: ImageParams,
    pub loader: ImageLoader,
    pub builtin: bool,
    state: Mutex<ImageState>,
}

#[derive(Debug)]
struct ImageState {
    metadata: ImageMetaData,
    need_metadata: bool,
    need_load: bool,
    /// Bytes of the file between reading the metadata and the pixels.
    file: Option<Vec<u8>>,
    /// What went wrong, until it was reported.
    failure: Option<Failure>,
    warning: Option<String>,
    /// Place in `DeviceScene::images`.
    image_info_id: Option<usize>,
}

#[derive(Clone, Debug)]
enum Failure {
    /// The picture is missing or damaged: it is drawn in pink, as in the original.
    Missing(String),
    /// This program cannot read it: the scene is refused.
    Unsupported(String),
}

impl ImageSingle {
    fn state(&self) -> MutexGuard<'_, ImageState> {
        self.state.lock().expect("no thread panicked while it held an image")
    }

    /// `ImageManager::load_image_metadata`
    fn load_image_metadata(&self, colorspaces: ColorSpaceConfig) -> MutexGuard<'_, ImageState> {
        let mut state = self.state();
        if !state.need_metadata {
            return state;
        }
        let mut metadata = ImageMetaData { colorspace: self.params.colorspace.clone(), ..ImageMetaData::default() };
        state.failure = None;
        let loaded = match &self.loader {
            ImageLoader::Sky(sky) => {
                sky.load_metadata(&mut metadata);
                true
            }
            ImageLoader::File(path) => match read_file(path) {
                Err(what) => {
                    state.failure = Some(Failure::Missing(what));
                    false
                }
                Ok(file) => match metadata.load_metadata(&file) {
                    Ok(()) => {
                        state.file = Some(file);
                        true
                    }
                    Err(what) => {
                        state.failure = Some(Failure::new(path, &what));
                        false
                    }
                },
            },
        };
        if !loaded {
            metadata.type_ = IMAGE_DATA_TYPE_BYTE4;
        }
        let warning = metadata.finalize(self.params.alpha_type, colorspaces);
        state.warning = warning.map(|warning| format!("image {}: {warning}", self.loader.name()));
        state.metadata = metadata;
        state.need_metadata = false;
        state
    }

    fn load_pixels(&self, state: &mut ImageState) -> Option<ImagePixels> {
        let metadata = &state.metadata;
        /* Ignore empty images. */
        if metadata.channels == 0 || metadata.width.max(metadata.height) == 0 {
            return None;
        }
        let path = match &self.loader {
            ImageLoader::Sky(sky) => return Some(sky.load_pixels(metadata)),
            ImageLoader::File(path) => path,
        };
        let file = match state.file.take() {
            Some(file) => Ok(file),
            None => read_file(path),
        };
        let pixels = file.map_err(Failure::Missing).and_then(|file| {
            metadata.load_pixels(&file).map_err(|what| Failure::new(path, &what))
        });
        match pixels {
            Ok(pixels) => Some(pixels),
            Err(failure) => {
                state.failure = Some(failure);
                None
            }
        }
    }
}

impl Failure {
    fn new(path: &str, what: &ImageError) -> Self {
        let text = format!("image {path}: {what}");
        match what {
            ImageError::Unsupported(_) => Failure::Unsupported(text),
            ImageError::Broken(_) => Failure::Missing(text),
        }
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let in_memory = memory_files().get(path).cloned();
    if let Some(bytes) = in_memory {
        return Ok(bytes.to_vec());
    }
    if path.is_empty() {
        return Err("an image without a file name".into());
    }
    if std::path::Path::new(path).is_dir() {
        return Err(format!("image {path}: is a directory"));
    }
    std::fs::read(path).map_err(|what| format!("image {path}: {what}"))
}

/// Representation of an UDIM image in the image manager.
#[derive(Debug)]
pub struct ImageUDIM {
    /// Negative kernel ID encoding offset into DeviceScene::image_texture_udims.
    pub id: i32,
    pub tiles: Vec<(i32, Arc<ImageSingle>)>,
}

/// Access handle for image in the image manager. Multiple shader nodes may
/// share the same image, and this class handles reference counting for that.
///
/// This may reference a single image, or a UDIM with multiple images.
#[derive(Clone, Debug, Default)]
pub enum ImageHandle {
    #[default]
    Empty,
    Single(Arc<ImageSingle>),
    Udim(Arc<ImageUDIM>),
}

impl PartialEq for ImageHandle {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (ImageHandle::Empty, ImageHandle::Empty) => true,
            (ImageHandle::Single(a), ImageHandle::Single(b)) => Arc::ptr_eq(a, b),
            (ImageHandle::Udim(a), ImageHandle::Udim(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl ImageHandle {
    pub fn clear(&mut self) {
        *self = ImageHandle::Empty;
    }

    pub fn empty(&self) -> bool {
        matches!(self, ImageHandle::Empty)
    }

    pub fn num_tiles(&self) -> usize {
        match self {
            ImageHandle::Udim(udim) => udim.tiles.len(),
            _ => 0,
        }
    }

    pub fn metadata(&self, manager: &ImageManager) -> ImageMetaData {
        let image = match self {
            ImageHandle::Empty => return ImageMetaData::default(),
            ImageHandle::Single(image) => image,
            ImageHandle::Udim(udim) => &udim.tiles[0].1,
        };
        image.load_image_metadata(manager.colorspaces).metadata.clone()
    }

    pub fn all_udim_tiled(&self, manager: &ImageManager) -> bool {
        match self {
            ImageHandle::Udim(udim) => udim
                .tiles
                .iter()
                .all(|(_, image)| image.load_image_metadata(manager.colorspaces).metadata.has_tiles_and_mipmaps),
            _ => self.metadata(manager).has_tiles_and_mipmaps,
        }
    }

    pub fn kernel_id(&self) -> i32 {
        match self {
            ImageHandle::Empty => KERNEL_IMAGE_NONE,
            ImageHandle::Single(image) => image.image_texture_id,
            ImageHandle::Udim(udim) => udim.id,
        }
    }

    /// The numbers of the images, for `device_load_images`.
    pub fn add_to_set(&self, images: &mut BTreeSet<i32>) {
        match self {
            ImageHandle::Empty => {}
            ImageHandle::Single(image) => {
                images.insert(image.image_texture_id);
            }
            ImageHandle::Udim(udim) => images.extend(udim.tiles.iter().map(|(_, image)| image.image_texture_id)),
        }
    }
}

/// Handles loading and storage of all images in the scene.
#[derive(Default)]
pub struct ImageManager {
    need_update_: bool,
    animation_frame: i32,
    images: Vec<Option<Arc<ImageSingle>>>,
    image_udims: Vec<Option<Arc<ImageUDIM>>>,
    num_udim_tiles: usize,
    udims_changed: bool,
    colorspaces: ColorSpaceConfig,
    /// Pictures that could not be loaded and other things the user should know. The caller empties it.
    pub warnings: Vec<String>,
}

/// Find UDIM tile numbers on disk matching a `<UDIM>` filename.
fn image_udim_tiles(filename: &str) -> Vec<i32> {
    let name = path_filename(filename);
    let Some((prefix, suffix)) = name.split_once("<UDIM>") else { return Vec::new() };
    let mut dirname = path_dirname(filename);
    if dirname.is_empty() {
        dirname = ".";
    }
    let Ok(entries) = std::fs::read_dir(dirname) else { return Vec::new() };
    let mut tiles: Vec<i32> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file = entry.file_name();
            let number = file.to_str()?.strip_prefix(prefix)?.strip_suffix(suffix)?;
            let is_tile = number.len() == 4 && number.bytes().all(|c| c.is_ascii_digit()) && entry.path().is_file();
            is_tile.then(|| number.parse().ok())?
        })
        .filter(|tile| (1001..=2000).contains(tile))
        .collect();
    tiles.sort_unstable();
    tiles
}

impl ImageManager {
    pub fn new(params: &SceneParams) -> Self {
        ImageManager { need_update_: true, colorspaces: params.colorspaces, ..Default::default() }
    }

    pub fn colorspaces(&self) -> ColorSpaceConfig {
        self.colorspaces
    }

    pub fn set_animation_frame_update(&mut self, frame: i32) -> bool {
        if frame != self.animation_frame {
            self.animation_frame = frame;
            return self.images.iter().flatten().any(|image| image.params.animated);
        }
        false
    }

    pub fn add_image(&mut self, filename: &str, params: &ImageParams) -> ImageHandle {
        if path_filename(filename).contains("<UDIM>") {
            let tiles = image_udim_tiles(filename);
            if !tiles.is_empty() {
                return self.add_image_tiles(filename, params, &tiles);
            }
        }
        ImageHandle::Single(self.add_image_texture(ImageLoader::File(filename.into()), params, false))
    }

    pub fn add_image_tiles(&mut self, filename: &str, params: &ImageParams, tiles: &[i32]) -> ImageHandle {
        if tiles.is_empty() {
            /* Don't do tile auto detection if explicitly provided with an empty array. */
            return ImageHandle::Single(self.add_image_texture(ImageLoader::File(filename.into()), params, false));
        }

        let udim_tiles = tiles
            .iter()
            .map(|&tile| {
                /* Since we don't have information about the exact tile format used in this code location,
                 * just attempt all replacement patterns that Blender supports. */
                let (u, v) = ((tile - 1001) % 10, (tile - 1001) / 10);
                let tile_filename = filename
                    .replace("<UDIM>", &format!("{tile:04}"))
                    .replace("<UVTILE>", &format!("u{}_v{}", u + 1, v + 1));
                (tile, self.add_image_texture(ImageLoader::File(tile_filename.into()), params, false))
            })
            .collect();
        self.add_udim(udim_tiles)
    }

    pub fn add_image_loader(&mut self, loader: ImageLoader, params: &ImageParams, builtin: bool) -> ImageHandle {
        ImageHandle::Single(self.add_image_texture(loader, params, builtin))
    }

    fn add_image_texture(&mut self, loader: ImageLoader, params: &ImageParams, builtin: bool) -> Arc<ImageSingle> {
        /* Find existing image. */
        let known = self.images.iter().flatten().find(|image| image.loader == loader && image.params == *params);
        if let Some(image) = known {
            return image.clone();
        }

        /* Find free image_texture_id. */
        let image_texture_id = self.images.iter().position(|image| image.is_none()).unwrap_or(self.images.len());
        if image_texture_id == self.images.len() {
            self.images.push(None);
        }

        /* Add new image. */
        let image = Arc::new(ImageSingle {
            image_texture_id: image_texture_id as i32,
            params: params.clone(),
            loader,
            builtin,
            state: Mutex::new(ImageState {
                metadata: ImageMetaData::default(),
                need_metadata: true,
                need_load: true,
                file: None,
                failure: None,
                warning: None,
                image_info_id: None,
            }),
        });
        self.images[image_texture_id] = Some(image.clone());
        self.tag_update();
        image
    }

    fn add_udim(&mut self, tiles: Vec<(i32, Arc<ImageSingle>)>) -> ImageHandle {
        /* Find existing UDIM. */
        let same = |udim: &&Arc<ImageUDIM>| {
            udim.tiles.len() == tiles.len()
                && udim.tiles.iter().zip(&tiles).all(|(a, b)| a.0 == b.0 && Arc::ptr_eq(&a.1, &b.1))
        };
        if let Some(udim) = self.image_udims.iter().flatten().find(same) {
            return ImageHandle::Udim(udim.clone());
        }

        /* Add new image, in the first place between the others that is large enough. (The original never uses a place again.) */
        let mut taken: Vec<_> =
            self.image_udims.iter().flatten().map(|udim| ((-udim.id - 1) as usize, udim.tiles.len() + 1)).collect();
        taken.sort_unstable();
        let mut place = 0;
        for (start, size) in taken {
            if place + tiles.len() + 1 <= start {
                break;
            }
            place = start + size;
        }
        let id = -(place as i32) - 1;
        self.num_udim_tiles = self.num_udim_tiles.max(place + tiles.len() + 1);
        self.udims_changed = true;
        let udim = Arc::new(ImageUDIM { id, tiles });
        match self.image_udims.iter_mut().find(|udim| udim.is_none()) {
            Some(free) => *free = Some(udim.clone()),
            None => self.image_udims.push(Some(udim.clone())),
        }
        self.tag_update();
        ImageHandle::Udim(udim)
    }

    fn device_update_udims(&mut self, dscene: &mut DeviceScene) {
        for slot in &mut self.image_udims {
            if slot.as_ref().is_some_and(|udim| Arc::strong_count(udim) == 1) {
                *slot = None;
            }
        }
        let device_udims = &mut dscene.image_texture_udims;
        if !std::mem::take(&mut self.udims_changed) {
            return;
        }
        device_udims.resize(self.num_udim_tiles).fill(Default::default());
        for udim in self.image_udims.iter().flatten() {
            let udim_data = &mut device_udims[(-udim.id - 1) as usize..];
            udim_data[0] = KernelImageUDIM { tile: udim.tiles.len() as i32, image_texture_id: 0 };
            for (data, (tile, image)) in udim_data[1..].iter_mut().zip(&udim.tiles) {
                *data = KernelImageUDIM { tile: *tile, image_texture_id: image.image_texture_id };
            }
        }
        device_udims.tag_modified();
    }

    fn device_free_image(&mut self, dscene: &mut DeviceScene, image_texture_id: usize) {
        let Some(image) = self.images[image_texture_id].take() else { return };
        if let Some(id) = image.state().image_info_id.take() {
            dscene.images[id] = Default::default();
            dscene.image_info[id] = KernelImageInfo::default();
        }
    }

    pub fn device_update(&mut self, dscene: &mut DeviceScene, params: &SceneParams) -> Result<(), SceneError> {
        if !self.need_update() {
            return Ok(());
        }
        self.load(dscene, params, None)?;
        self.need_update_ = false;
        Ok(())
    }

    /// Loads some images before the others, for displacement. `images`: from [`ImageHandle::add_to_set`].
    pub fn device_load_images(
        &mut self,
        dscene: &mut DeviceScene,
        params: &SceneParams,
        images: &BTreeSet<i32>,
    ) -> Result<(), SceneError> {
        self.load(dscene, params, Some(images))
    }

    /// The images are loaded at the same time, but get their places in the order of their numbers, so that a scene always
    /// gives the same arrays. (The original gives them out as the threads come.)
    fn load(
        &mut self,
        dscene: &mut DeviceScene,
        params: &SceneParams,
        only: Option<&BTreeSet<i32>>,
    ) -> Result<(), SceneError> {
        /* Set mip bias for tiled images based on texture resolution. */
        dscene.data.image.mip_bias =
            if params.texture_resolution < 1.0 { -log2f(params.texture_resolution) } else { 0.0 };

        /* Update UDIM ids. */
        self.device_update_udims(dscene);

        /* Resize devices arrays to match. */
        let known = dscene.image_textures.len();
        if known < self.images.len() {
            dscene.image_textures.resize(self.images.len())[known..].fill(Default::default());
        }

        /* Free and load images. */
        let mut to_load = Vec::new();
        for id in 0..self.images.len() {
            let Some(image) = &self.images[id] else { continue };
            if only.is_some_and(|only| !only.contains(&(id as i32))) {
                continue;
            }
            if Arc::strong_count(image) == 1 {
                self.device_free_image(dscene, id);
            } else if image.state().need_load {
                to_load.push(image.clone());
            }
        }
        let loaded = parallel_map(to_load.len(), |i| {
            let image = &to_load[i];
            let mut state = image.load_image_metadata(self.colorspaces);
            let pixels = image.load_pixels(&mut state);
            let scale_factor = scale_factor(&state.metadata, params);
            (pixels.map(|pixels| to_device(pixels, &state.metadata, scale_factor)), scale_factor)
        });

        let mut unsupported = None;
        for (image, (pixels, scale_factor)) in to_load.iter().zip(loaded) {
            let mut state = image.state();
            let metadata = &state.metadata;
            let mut tex = KernelImageTexture {
                width: metadata.width as i32,
                height: metadata.height as i32,
                interpolation: image.params.interpolation as u8,
                extension_s: image.params.extension_s as u8,
                extension_t: image.params.extension_t as u8,
                use_transform_3d: 0,
                transform_3d: transform_identity(),
                average_color: metadata.average_color,
                channels: image_data_type_channels(metadata.type_) as u8,
                ..Default::default()
            };
            let data_type = metadata.type_ as u8;
            /* At full size the place is taken before the pixels are read, and stays empty when they turn out to be damaged.
             * A picture to be scaled down takes its place only when it is there. */
            let takes_place = pixels.is_some() || !(scale_factor > 0.0 && scale_factor < 1.0);
            if metadata.channels > 0 && metadata.width.max(metadata.height) > 0 && takes_place {
                let id = dscene.images.len();
                dscene.images.push(Default::default());
                dscene.image_info.resize(id + 1);
                dscene.image_info[id] = KernelImageInfo::default();
                if let Some((pixels, width, height)) = pixels {
                    tex.image_info_id = id as u32;
                    dscene.images[id] = pixels;
                    dscene.image_info[id] = KernelImageInfo {
                        data_type,
                        interpolation: tex.interpolation,
                        extension_s: tex.extension_s,
                        extension_t: tex.extension_t,
                        width: width as u32,
                        height: height as u32,
                        inv_width: 1.0 / width as f32,
                        inv_height: 1.0 / height as f32,
                        ..Default::default()
                    };
                }
                state.image_info_id = Some(id);
            }

            /* Update image texture device data. */
            dscene.image_textures[image.image_texture_id as usize] = tex;
            dscene.image_textures.tag_modified();
            state.need_load = false;

            self.warnings.extend(state.warning.take());
            match state.failure.take() {
                None => {}
                Some(Failure::Missing(what)) => self.warnings.push(what),
                Some(Failure::Unsupported(what)) => {
                    /* Asked again with the next update. */
                    state.need_metadata = true;
                    state.need_load = true;
                    unsupported.get_or_insert(what);
                }
            }
        }
        match unsupported {
            Some(what) => Err(SceneError::new(what)),
            None => Ok(()),
        }
    }

    pub fn tag_update(&mut self) {
        self.need_update_ = true;
    }

    pub fn need_update(&self) -> bool {
        self.need_update_
            || self.images.iter().flatten().any(|image| Arc::strong_count(image) == 1)
            || self.image_udims.iter().flatten().any(|udim| Arc::strong_count(udim) == 1)
    }
}

/// By how much a picture is made smaller.
fn scale_factor(metadata: &ImageMetaData, params: &SceneParams) -> f32 {
    /* Compute texture resolution scale factor from texture size limit. */
    let mut texture_resolution = params.texture_resolution;
    let max_dim = metadata.width.max(metadata.height) as i32;
    if params.texture_limit > 0 && max_dim > params.texture_limit {
        texture_resolution = texture_resolution.min(params.texture_limit as f32 / max_dim as f32);
    }

    /* Compute scale factor rounded down to nearest power of 2. */
    if texture_resolution < 1.0 { powf(2.0, floorf(log2f(texture_resolution))) } else { 1.0 }
}

/// The second half of `ImageCache::load_full`: a smaller picture if wanted, and memory that begins at a multiple of 16.
fn to_device(pixels: ImagePixels, metadata: &ImageMetaData, scale_factor: f32) -> (DeviceImage, usize, usize) {
    match pixels {
        ImagePixels::Byte(p) => scale::<u8>(p, metadata, scale_factor),
        ImagePixels::Ushort(p) => scale::<u16>(p, metadata, scale_factor),
        ImagePixels::Half(p) => scale::<Half>(p, metadata, scale_factor),
        ImagePixels::Float(p) => scale::<f32>(p, metadata, scale_factor),
    }
}

fn scale<T: ImageNumber>(pixels: Vec<T>, metadata: &ImageMetaData, scale_factor: f32) -> (DeviceImage, usize, usize) {
    let (width, height) = (metadata.width, metadata.height);
    if scale_factor > 0.0 && scale_factor < 1.0 {
        let components = if metadata.is_rgba() { 4 } else { 1 };
        let (pixels, width, height) = util_image_resize_pixels(&pixels, (width, height), components, scale_factor);
        (DeviceImage::new(&pixels), width, height)
    } else {
        (DeviceImage::new(&pixels), width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udim_tiles_are_files() {
        let folder = std::env::temp_dir().join(format!("render-scene-udim-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("a_1004.png")).unwrap();
        for name in ["a_1012.png", "a_1001.png", "a_2000.png", "a_1000.png", "a_2001.png", "a_101.png", "a_01003.png", "b_1005.png", "a_1006.jpg"] {
            std::fs::write(folder.join(name), "").unwrap();
        }
        let tiles = image_udim_tiles(folder.join("a_<UDIM>.png").to_str().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(tiles, [1001, 1012, 2000]);
    }
}
