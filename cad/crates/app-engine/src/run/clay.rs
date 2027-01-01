//! Soft forms: a cage becomes an exact solid, or a surface where it is open.
use ecad_say::{say};
use super::{Made, Run};
use crate::fault::{Do, Fault, no, sentence};
use crate::store::Mix;
use app_doc::Step;
use app_doc::steps::{Blend, Clay};
use kern_form::Cage;
use kern_math::Transform;
use kern_occt::Occt;
use kern_script::Kernel;

impl Run<'_> {
    pub(super) fn clay(&mut self, s: &Step, q: &Clay) -> Do<()> {
        let frame = self.frame(&q.on)?;
        self.did.frame = Some(frame);
        if q.cage.0.faces.is_empty() { return no(say!("There is no form yet. Open it and begin with a box, a ball, a cylinder or a ring")); }
        let cage: Cage = q.cage.0.moved(&Transform::from_frame(&frame));
        let open = !cage.check().map_err(|t| Fault::new(format!("{}: {}", sentence(&t.why), t.hint)))?.closed();
        if self.bodies.is_empty() && matches!(q.result, Blend::Cut | Blend::Common) { return no(say!("There is nothing to cut yet. Let the form be a body of its own")); }
        let f = self.eng.own(s.id, 0);
        let made: Vec<Made> = self.op(Mix::new("form").text(&cage.to_text()).int(f).done(), f, |cx| Occt.form(cx, &cage))?;
        self.know_pieces(f, &made)?;
        self.did.forms = Some(cage.into());
        self.blend(s, made, if open { &Blend::Skin } else { &q.result })
    }
}
