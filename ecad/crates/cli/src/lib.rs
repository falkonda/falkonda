//! The command `ecad`: everything that the window can do, without one.

mod advice;
mod along;
mod around;
mod block;
mod supply;
mod buy;
mod case;
mod cases;
mod draw_pads;
mod draw_part;
mod instead;
mod arrange;
mod conducted;
mod convert;
mod curve;
mod cycle;
mod coil;
mod drag;
mod build;
mod drawing;
mod exchange;
mod diff;
mod distances;
mod draw;
mod earlier;
mod drc;
mod erc;
mod edge;
mod eye;
mod noise;
mod quality;
mod pair;
mod packed;
mod pairs;
mod returns;
mod vna;
mod fab;
mod fanout;
mod feed;
mod factory;
mod files;
mod art;
mod fill;
mod first;
mod flex;
mod frame;
mod fix;
mod ibis;
pub use ibis::shared as shared_models;
mod import;
mod info;
mod intent;
mod make;
mod mask;
mod repair;
mod web;
mod slot;
mod solder;
mod repeat;
mod names;
mod print;
mod join;
mod judge;
mod keep_out;
mod layers;
mod layouts;
mod measure;
mod measured;
mod model;
mod merge;
mod metal;
mod mistakes;
mod netlist;
mod new;
mod number;
mod parts;
mod keyboard;
mod line_up;
mod etch;
mod mill;
mod phone;
mod pins;
mod place;
mod backdrill;
mod cost;
mod balance;
mod probes;
mod cable;
mod product;
mod program;
mod replace;
mod table;
mod teardrops;
mod roles;
mod route;
mod rules;
mod roundtrip;
mod script;
pub mod serve;
mod bench;
mod ages;
mod battery;
mod cracks;
mod exact;
mod broken;
mod misuse;
mod impedance;
mod live;
mod stops;
mod shift;
mod signals;
mod shocks;
mod simulate;
pub mod skill;
mod pdf3d;
mod pinout;
mod stencil;
mod specctra;
mod remarks;
mod step;
mod panel;
mod pattern;
mod suits;
mod swap;
mod body;
mod sheets;
mod team;
mod tidy;
mod stubs;
mod tie;
mod trace;
mod track;
mod track_ends;
mod track_mask;
mod tune;
mod update;
pub mod upgrade;
mod variants;
mod view;
mod vias;
mod shape;
mod why;
mod widths;
mod wind;

use std::process::ExitCode;

const HELP: &str = "\
ecad: tools for KiCad boards and schematics

  ecad roundtrip [-v] PATH...   read and write files, and check that nothing changes
  ecad new FOLDER/NAME          a new project: an empty schematic, and an empty board beside it
  ecad new FOLDER/NAME --with 'ESP32, battery with charger, temperature, small display, two buttons'
                                a new project with a schematic of finished blocks that is right and joined, and a first
                                program for the board; `ecad new --blocks` lists what there is
      --make                    also the board with its tracks, and the files for the factory
      --cell 2000               what the battery holds, in mAh, else 1000: it sets how fast it is charged
      --no-program              without the first program (main.py, for MicroPython)
  ecad info PATH...             what is on a board, or what we cannot read on many. Of Gerber files or ODB++:
                                which file is which layer, and what a board of them would have
  ecad speed BOARD              how fast the window is on this board: opening, moving, dragging a part with live
                                checks, undo, copper, 3D. Marks where one would feel a wait; --json; --no-card
                                without a graphics card. Nothing is changed
  ecad import FILE [FOLDER]     make a project of a design from another program: Altium, Eagle,
                                Allegro, OrCAD, PADS, DipTrace, CADSTAR (.cpa, .csa), P-CAD
                                (.pcb and .sch as ASCII), LTspice (.asc), Sprint-Layout (.lay6),
                                gEDA (.pcb and .sch), or EasyEDA
                                (.epro, .epro2, or the .json files that EasyEDA Standard exports,
                                or a zip of them).
                                Also Gerber files with their drill files, or ODB++: one of them, their folder,
                                or a packed one. Tracks, pads and nets come back as far as the files say
  ecad import OLD [FOLDER]      a folder or a zip: all designs in it and below become projects, and
                                its libraries become your own, for every project
      --no-parts                only the designs
      --parts-to FOLDER         keep the libraries there
  ecad convert FILE...          make files of today from .sch and .lib files of KiCad 5 and older
      --replace                 even if there are such files already
  ecad draw FILE PICTURE.png    draw a board or a page of a schematic
      --back  --page NUMBER  --width PIXELS  --at X Y WIDTH_IN_MM
      --colors NAME             dark, light, contrast or kicad, or a colour file of KiCad (.json)
  ecad print FILE OUT.pdf       all pages of a schematic, or all layers of a board in true size
      or OUT.svg                a file for each page or layer
      --page N                  only this page of a schematic
      --layers F.Cu,Edge.Cuts   these layers on one page, the last on top; --back: from behind
      --black  --scale NUMBER   without colours; larger or smaller
      --no-frame                boards without the page frame and title block
  ecad build BOARD [OUT.html]   a page for soldering by hand, for any browser and without a network: the board from both
                                sides, the parts in the order that is easiest, which way round each goes, and ticks for
                                what is placed and soldered. It has all variants; --variant NAME takes only one
  ecad web FILE [OUT.html]      the design as one page to look around in, for whoever has no program for boards: every
                                sheet and the board, to search, to click a part or a net and find it on both. Any
                                browser opens it without a network, so it can be sent or put on a website.
                                --only takes the named file alone; --variant NAME
  ecad drawing BOARD OUT.pdf    drawings for the board house and for assembly: sizes, layers, holes, notes, and
                                where each part goes; OUT.svg makes a file for each sheet
  ecad drawing BOARD            what is on each sheet, with its name. What you change is kept beside the board and
                                follows it; --sheet NAME says on which sheet, or it is the first
      add size J1.1 H1          a size between two places: pads, parts, holes, \"edge left bottom\" or 12.5,30;
                                --level  --upright  --off MM from the board  --tolerance 0.1 or 0.2,0
      add diameter|radius|angle PLACE...   an angle needs three places, the second is its corner
      add note \"TEXT\" [X,Y]     --to PLACE gives it an arrow, --letters MM makes it larger
      add view NAME [X,Y]       board, front, back, side, \"right side\" or a layer; --scale 2:1  --title TEXT
                                --area J1, or X,Y X,Y: only this part of the board, larger
      add table NAME [X,Y]      layers, holes, screws, parts, or pins J1
      add sheet TITLE           an empty sheet of your own; --paper A4
      move NAME X,Y | --by X,Y  change NAME --scale --words --tolerance --off
      remove NAME | sheet       back NAME | back sheet NAME brings back what was there by itself
      paper A2   title TEXT     again: the sheet as it was made by itself
  ecad factory BOARD [NAME]     which factory can make what is on the board, what is outside its limits, and what
                                costs extra
  ecad ipc2581 BOARD OUT.xml    the whole board in one file for a factory (IPC-2581 C): copper, holes, layers,
                                nets and parts
  ecad odb BOARD OUT.tgz        the same in the format ODB++
  ecad step BOARD OUT.step      the board with its parts for mechanical programs, holes and round edges exact
      --no-parts  --vias        the bare board; also the holes of vias
      --all-parts               also parts that are not fitted
      --flat  --fold 50         a board with bends flat, or half folded, instead of folded as its bends say
  ecad pdf3d BOARD OUT.pdf     the board with its parts in a PDF that can be turned in Adobe Acrobat Reader, and a
                                still picture of it for all other programs; --no-parts, --all-parts, --flat, --fold
  ecad photo BOARD OUT.png      a picture of the finished board with its parts, clear all around it, for a shop, a page
                                or a guide: from the front, or --back, --angle, --turn DEGREES --tilt DEGREES
      --width 2000  --on white  how many points across; a ground behind it, also as #RRGGBB
  ecad pinout BOARD OUT.png     the board from above with a label at each pin of its plugs: what it is called and which
                                pin of the chip it reaches. OUT.svg stays sharp at any size. PART... labels these
                                instead; --back, --width 1600, --on white, --no-parts
  ecad stencil BOARD OUT.stl    a stencil for solder paste to print in 3D, with a low wall that holds it on the board;
                                OUT.svg has the openings as lines for a cutter. --back, --flat leaves out the wall,
                                --thick 0.2, --gap 0.2 between board and wall, --wall 5, --high 1.2
  ecad glb BOARD OUT.glb        the board with its parts for Blender and web pages (glTF 2.0), each part by its name
                                Both take --no-parts, --all-parts, --flat, --fold, --variant NAME
  ecad etch BOARD OUT.pdf      the copper to print for etching at home, by toner or light: true size, mirrored where it
      or OUT.svg                has to be, a white point in each hole for the drill, crosses and a line to measure
      --negative  --drill MM    for film that gets hard in light; how wide the point is (0.3); --real-holes: without
  ecad mill BOARD [FOLDER]     G-code to mill the board at home: gaps around the copper, holes and outline, one file a tool.
                                Says which tracks are too close for the bit. --cut MM or --bit DEGREES TIP, --depth MM,
                                --clear MM (copper taken away around tracks), --edge MM (cutter of the outline), --step MM,
                                --tabs N, --widest-drill MM, --feeds COPPER BOARD DOWN, --spindle N, --anyway
  ecad board-view BOARD OUT.brd  parts, pins and nets for OpenBoardView, which shows a repairer what a probe touches
  ecad art BOARD PICTURE        puts a logo or a picture on the board: SVG, PNG, JPEG, GIF, BMP or WebP
      --as print                as print, or bare (copper that shines), copper, open (without solder mask), or colors:
                                each place gets the look of the board that is closest, from print, gold and mask
      --width MM  --at X Y      how wide, and where its middle is; else half as large as the board, at the free place next to its middle
      --back  --invert          on the back; the light places instead of the dark ones
      --dots  --dark PERCENT    grey as dots, for photos; how much counts as dark
  ecad art PICTURE NAME.kicad_mod   the same as a footprint for a library
  ecad label BOARD TEXT         words in a filled box, as beside plugs: --ends round, square, pointed, left, right or none
      --height MM  --at X Y     how high the box is, and where its middle is. --as, --back as above, --font NAME, --thin
  ecad code BOARD TEXT          a QR code: a link, a serial number. KiCad 10 and newer can change it
      --type KIND  --width MM   or microqr, datamatrix, code128, code39; without a width as small as a phone still reads
  ecad netlist SCHEMATIC        what connects to what, under KiCad's net names
  ecad simulate SCHEMATIC       simulate what the schematic or its workbook asks for
      --run \".tran 1u 10m\"     or an analysis of your own: .op, .dc, .ac or .tran
      --show \"V(/out)\"         signals to show, such as I(R1), P(U1) or db(V(/out)/V(/in))
      --measure \"RMS V(/out)\"  also MIN, MAX, AVG, PP, INTEG, FIND, WHEN and TRIG
      --step R1=1k,2k,5k       again with other values of a part, or temp=-40,25,85; 1k..10k*5 for five
      --spread 200  --worst    so many times with each part somewhere within its tolerance: how far the
                               numbers go, and which part it comes from; and the worst that can be
      --tolerance R1=0.1%      or R=5% C=20%. Else the field Tolerance counts, or 1 % for resistors,
                               10 % for capacitors and 20 % for coils
      --input V1               for .ac: where a signal of 1 V comes in, if no source says it
      --supply /VIN=12         feed a net with a steady voltage, as through a plug; repeat it for more
      --signal /in=0.1,1k      put a sine in at a net: volts from the middle to the top, and hertz
      --board [FILE.kicad_pcb]  the same once more with the copper of its board in the circuit: what each
                               signal loses there, at which pin, and why
      --table FILE.csv          save all values
      --signals                 list the signals that there are
      --netlist                 write the netlist for SPICE instead
      --measured FILE           lay what was really measured over an analysis over time, with the likely reason for
                                a difference: other values of parts are tried. --as CH1=/out says where it was
  ecad simulate FILE.cir        the same for a netlist for SPICE (.cir .ckt .sp .spi .spice .net)
  ecad model SCHEMATIC U1 FILE [NAME]
                                give a part the SPICE model that its maker offers (.lib .mod .cir .sub …): its
                                pins are found by what the maker calls them, the file goes into models/
      --pins 3=inp,2=inn        join these yourself: a pin of the part and one of the model; -=trim leaves one
                                open that the part doesn't have
      --try                     only show which pins would belong together
      --usual                   take it away: the usual model for its kind again
  ecad simulate BOARD           power up a whole board: voltages, currents and heat. Parts without
                                a model get one that is common for their kind
      --supply VIN=12           a voltage that you know better
      --load +3V3=0.5           a current that something outside takes, or a part: U1=80m
                                Q1=2.6W is the heat of a part that takes nothing by itself
                                (a field Load of the part keeps it: 2A, 5W, 1A 3A or +1V0=3A +1V8=1A)
      --around 40  --wind 1     the temperature around the board, and moving air in m/s
      --case [CASE.step]        in its case, as `ecad case` finds or has kept it
      --picture WARM.png        a picture of how warm both sides get
      --lost +3V3               how much of this supply is lost on the way to each part, or of the voltage of
                                GND; with --picture its copper in colours
      --table FILE.csv          save how all supplies come up when the board is plugged in, and what
                                happens to them when all chips take their most at once
      --all  --netlist          list every part and its model; write the netlist for SPICE
      --netlist --over-time     that of the board when it is plugged in
  ecad first BOARD              the first switch-on of the real board: what to look at, where to measure, what
                                it should be, and what is probably broken if it is not
      --measured FILE           take the voltages from a file of an oscilloscope; --as CH1=+3V3 says where it was
      +5V=5.02 +3V3=1.1         what your meter showed: names the likely causes, and where to measure next
      --supply VIN=12           a voltage that you know better
  ecad case BOARD [CASE.step]   the board in its case: do plugs, buttons, lamps and screens meet their openings, is
                                anything in the way, can a finger reach the mains, do antennas get out, and how
                                warm it gets inside. The place of the board is found by its screw holes
      --place 2  --find         another place that fits; look for it again
      --move 0,1.5,0  --turn 90 --flip   move the board (mm, in the axes of the case) or turn it; --at X,Y,Z
      --made-of [lid=]aluminium what the case or a piece of it is made of
      --up -z  --hangs          which way is up, and that it doesn't stand on a table; --stands
      --pad U1 U2  --fan 10     parts with a pad to the case, a fan with 10 m³ an hour; --no-pads, --no-screws
      --load U1=2W              and --supply, --around, --wind and --variant, as for `ecad simulate`
      --no-warmth  --all        only what fits; also all pieces, places and parts
      --keep  --json            keep it beside the board (BOARD.ecad_case); all of it for other programs
  ecad case PRODUCT.ecad_product [CASE.step]   all boards of a product in one case: also what boards do to each other,
                                which cable is too short or has no room, and how they warm each other
      --board eye               which board --place, --find, --move, --turn, --flip and --at mean
      --outside eye  --inside eye   a board that is not in this case; one that is after all
      --pad main.U1  --load main.U1=2W   parts are named with their board
  ecad coil WORDS [BOARD]       coils and flat transformers made of tracks, two or three that do what the words say:
                                '10 uH, 1 A, at most 20 mm wide', 'nfc tag along the edge', 'charging 5 W over 5 mm',
                                'metal sensor 18 mm', 'transformer 24 V to 5 V 3 A 300 kHz'
      --put 1                   puts the first one on the board, clear of other copper
      --as L1                   in the place of this part, which keeps its nets; or the name of a new one
      --nets SW,+5V  --at X,Y   for a new one: the nets of its pads, and where its middle goes, in mm
      --into FILE.kicad_mod     writes it as a footprint
  ecad coil BOARD               the coils of tracks on a board, with what they do
  ecad coil BOARD L1 --size 25x20  --turns 12  --track 0.3  --gap 0.2   changes one: before and after side by side
  ecad conducted BOARD          noise that switching converters send back into the supply cable, from 150 kHz to
                                30 MHz, against the limits of CISPR 32 and 25, and the smallest EMI filter that
                                brings it below without making the supply unstable. An estimate, never a pass
      --limit b                 for homes (also FCC part 15 class B); a for offices, 25-1 to 25-5 for cars
      --room 6                  so many dB below the limit a filter has to bring it
      --draw  --draw 2          draws the first or second filter into the schematic, at the plug. The schematic
                                lies beside the board with the same name, or comes with --into SCHEMATIC
      --at J1                   only what comes in at this plug
      --supply VIN=12           a voltage that you know better
      --all  --table FILE.csv   every tone; before and after the filter as a table
  ecad shocks BOARD             sparks from hands and cables at every plug and button, and the kick of relays, motors and
                                other coils that are switched off: what breaks, which protection is missing, too weak
                                or too far away, and the smallest thing that helps. No test in a laboratory
      --kv 8                    how strong the sparks are; 4 kV is what devices for homes and offices must bear
      --at J1  --at J1.2        only this plug, button, relay or motor, or one pin, with who gets how much of it
      --table FILE.csv          voltages and currents over time, with --at; --netlist writes it for SPICE
      --supply VIN=12           a voltage that you know better
      --all                     also what bears it, and every plug inside of the device in full
  ecad broken BOARD [PART...]   break each part once, open, shorted and turned round: what dies, how hot it gets,
                                and whether the test of the board finds it. It doesn't make a board safe
      --test +3V3,+5V           where your test measures; else at the test points, or at the supplies
      --limit 1A                the most that the supply of the board gives
      --supply VIN=12           and --load, --around, --wind, --case and --variant, as for `ecad simulate`
      --all                     also the faults that nobody sees
      --table FILE.csv          the whole list, with an empty column for who has checked each line
  ecad cycle BOARD              switch it on slowly, live and with a long cable, take its supply away for 10 ms, unplug
                                it, and plug it in again at the worst moment: current at the plug, jumps, order of the
                                supplies, chips that start too early or not anew, and chips that are fed through a pin
      --program FILE            run this through the breaks too (or U3=FILE); else the newest program beside the board
      --no-program              without any
      --supply VIN=12           and --load, --variant, as for `ecad simulate`
      --table FILE.csv          all curves
  ecad misuse BOARD [PLUG...]   what people do wrong at the plugs: battery turned round, 24 V into the 5 V plug, a plug
                                in the wrong socket, an output on ground, a wet finger. What survives, what dies, and
                                which circuit of a few cents saves it
      --draw [N]                draws the best circuits into the schematic, or number N of the list
      --into FILE.kicad_sch     the schematic, if it isn't beside the board with the same name
      --volts 24V               this wrong voltage, in place of the usual ones; no more than 60 V
      --limit 2A                the most that a supply outside gives
      --supply VIN=12           and --around and --variant, as for `ecad simulate`
      --all                     what happens in full, also where nothing breaks
      --table FILE.csv          the whole list, with an empty column for who has checked each line
  ecad ages BOARD               what wears out or gets empty first, in years, and what would help: capacitors,
                                relays, fans, lamps, batteries, memories, plugs and buttons. A part of which
                                nothing is known is named
      --often K1=20/day         how often a part is used: /day, /week, /month, or /hour while it is on (field Used)
      --on 8                    hours a day that the board is on; else it is always on
      --run 20                  let its program run for so many seconds, and count how often it switches
                                relays and writes to memories; --program FILE if it isn't beside the board
      --supply VIN=12           and --load, --around, --wind and --variant, as for `ecad simulate`
      --case [CASE.step]        in its case, where it gets warmer and lasts less long
      --all  --table FILE.csv   all of them; save the list
  ecad battery BOARD            how long a battery lasts while the board runs its program: what it takes awake, asleep
                                and while it sends, which part eats the most, and what would help most
      --battery 'LiPo 1200 mAh' what feeds it, also CR2032 or 3xAA; else its field Capacity
      --from J2                 the battery, the plug for it, or a net; else the one found
      --program FILE.elf        if it isn't beside the board; --wifi, --password and --internet, as for `ecad live`
      --run 60                  watch it for so many seconds at least; else 10, and three rounds of sleep
      --supply VIN=12           and --load, --around and --variant, as for `ecad simulate`
      --all  --table FILE.csv   all of them; save the list
  ecad cracks BOARD             which solder joints crack first, by where the board is used: warm and cold, shaking and
                                falls, after how long, and what helps
      --use 'in a pocket'       one use in full: desk, pocket, outside, machine, truck, car, bonnet, engine
      --warm 60=2/day           your own numbers: 60 °C colder and warmer, twice a day
      --shake 3@120=20          3 g at 120 Hz for 20 hours a year, or g²/Hz at each Hz: 10:0.015,500:0.0002=20
      --fall 1.5                from so many metres
      --leaded                  soldered with lead
      --supply VIN=12           and --load, --around, --wind, --case and --variant, as for `ecad simulate`
      --all  --table FILE.csv   all of them; save the list
  ecad exact BOARD [PIN...]     how exactly it measures a voltage, a current, a temperature or a weight: what it is
                                off by over warmth and age, which part is to blame, and what a better one brings.
                                Without a pin all that the board measures; else as U1.PA0, a net, or U3.1-U3.7
      --sensor J3=\"ntc 10k 3950 1%\"   what hangs at a plug; also pt100, \"bridge 2mV/V 5kg\", volts, amps, ohms.
                                It can stand in the field Sensor of the part
      --from J3                 where it comes in, if there are several ways
      --warm -20..60 --years 5  how cold and warm it gets, and how old; else 0..50 °C and 10 years
      --samples 16 --rate 100   the program takes the mean of 16, with so many a second
      --at 25                   look at this value; --gain 3 the third range of the converter; --band 0.1..10k in Hz
      --quiet                   without the noise of the board's own converters
      --supply VIN=12           and --load, --around, --wind and --variant, as for `ecad simulate`
      --table FILE.csv          all about one of them, for a spreadsheet
  ecad live BOARD STEP...       run the board as if it lay on the table: which lights shine, what swings
      press SW1  release SW1    a button; on SW2 and off SW2 for a switch
      set RV1=0.3               a knob, from 0 to 1; also a dial without an end (one turn) and the light on a sensor
      set U1.PB0=high           a pin that a program would move: high, low, free, 5Hz, or 1kHz@20
                                for one that is high for 20 % of the time
      pull J1  plug J1          a cable or battery
      say \"text\\n\"           type something to the serial port of the processor
      wait 0.2                  so many seconds between the steps
      stop \"LED falls\"          from then on the board stands still when that happens, and tells the line of the
                                program that ran. Also \"LED rises\", \"+3V3 < 3\", \"+3V3 > 3.4\",
                                main.c:42, or the name of a function
      serve                     let it run at its real pace until Ctrl+C, so that a browser can open
                                its web page; serve 60 for a minute
      join                      join the Wi-Fi network that the board opens itself
      phone                     what a phone near a board with Bluetooth does. It joins the board first:
                                phone join; phone read NAME; phone write NAME=TEXT, or NAME=\\x01 for a
                                byte; phone listen NAME, to be told when it changes; phone leave
      sensor                    a sensor near a board that looks for one over Bluetooth. It fits the
                                program by itself. sensor Temperature=30, or sensor 1=TEXT for its first
                                value; sensor name=TEXT; sensor service=NUMBER; sensor add=NUMBER for
                                one more value; sensor off and sensor on
      --wifi NAME  --password TEXT  another router than the one that the program looks for
      --internet                let the program reach the internet
      --program [U1=]FILE.hex   the program of a processor (ATmega328P, STM32F103, STM32F4,
                                nRF52, RP2040, ESP32, S2, S3, C3, C6, H2), also .elf, .bin, .uf2
                                or, for nRF52, RP2040 and ESP32 but the H2, main.py.
                                Without it, the newest one near the board is taken
      --gdb [PORT]              let debuggers of this computer join the program: gdb, VS Code. Port 3333
      --watch A,B               only these nets; --table FILE.csv: save what they do
      --measured FILE           lay what was really measured over it, as for `ecad measured`: it is lined up by itself,
                                the difference is told in numbers with its likely reason, and buses are read out
      --as CH1=SDA              where a channel was, if its name doesn't say it and it isn't found right
      --netlist                 write the netlist for SPICE
  ecad measured FILE            what an oscilloscope or a logic analyser saved: levels, frequencies, and what I2C, SPI
                                and serial ports say. CSV and text files of Rigol, Siglent, Tektronix, Keysight,
                                Rohde & Schwarz, LeCroy, PicoScope, Digilent, Saleae, Hantek, GW Instek and sigrok,
                                other tables with times, .sr, .vcd and .wav
      --sampled 1us             the time from one value to the next, if the file doesn't say it
      --all                     everything that was said on buses
  ecad erc SCHEMATIC            find electrical mistakes
      --errors                  leave out warnings
      --all  --json             add what the project excluded; print for programs
  ecad number SCHEMATIC         give a number to the parts that have none
      --all  --regroup          to all parts, and also decide again which units go together
      --by-rows  --by-columns  --hundreds  --thousands  --after NUMBER  --try
      --dotted  --digits 3  --plain   R2.1 on sheet 2, or R001; new parts go on like the others
  ecad sheets SCHEMATIC         all pages with their numbers; `in-order` numbers them as they lie in each other, and
                                `NAME 3` makes a sheet page 3
  ecad tidy SCHEMATIC           make all pages easier to read; what is connected stays the same
      --try                     only tell what would change
  ecad around SCHEMATIC [CHIP...]
                            what is missing around chips, why, and how sure that is
      --add                     also draw it and connect it
  ecad feed SCHEMATIC           which supplies nothing feeds
      --add                     also draw a connector for them
  ecad bus NAME                 writes a short name of a bus out as KiCad reads it: 'D[0..3]_P', 'L[0..3]{+ -}',
                                'M[0..1]_[0..3]', or such names within braces
  ecad tie SCHEMATIC NET NET... nets that meet at one place of the board, such as grounds: the first one with all
                                others. Without nets it lists those that have a name
      --wide  --through         for several amperes, or with holes through the board; --sheet NAME
  ecad label-pins SCHEMATIC PART...   each open pin of these parts gets a label with its name, but supplies. Nothing gets
                                joined: a name that is there already is used with that of the part, U2_SDA. --try
  ecad pair SCHEMATIC PLUS MINUS [NAME]
                                names two nets NAME_P and NAME_N, so that they are a differential pair for the
                                autorouter, the rules and the checks
  ecad join SCHEMATIC CHIP CHIP [INTERFACE]
                            which pins of two chips belong together, such as I2C or USB
      --add                     also connect them
  ecad mistakes SCHEMATIC       swapped lines, missing pull-ups, too high levels, battery plugs
  ecad block SCHEMATIC make NAME PART...
                            give parts a page of their own, with a box and pins in their place
  ecad block SCHEMATIC again NAME
                            use a block once more
  ecad block SCHEMATIC keep NAME [--replace]
                            keep a block for other projects, with its finished layout if the board
                            beside the schematic has one
  ecad block SCHEMATIC put NAME
                            add a block that was kept; `ecad block list` shows them
  ecad block SCHEMATIC ready usb-c [--power-only]
                            add a USB-C input with all that belongs to it
  ecad block SCHEMATIC ready supply \"12 V battery, 5 V at 3 A, quiet\"
                            work out a supply from the datasheets, say why, and add the best one.
                            Its parts come to the board with a finished layout
      --try                     only show two or three of them side by side
      --chip NAME               take this one of them
      or --in LOW[-HIGH] --out VOLTS --current AMPS [--air DEGREES]
         [--wish quiet|cool|small|cheap]   the same in numbers
  ecad supply SCHEMATIC [CHIP]
                            whether its switched supplies stay calm: the margin of their control loops, and
                            how far they dip if the load jumps
      --calm                change the parts at the amplifier so that it is calm
      --in LOW[-HIGH]  --current AMPS   where the page does not say it
      --curve               gain and phase over frequency
      --gm 1160u --power-gm 17 --limit 14.5 --frequency 500k --feedback 0.6
                            from the data sheet of a chip that is not known here: the transconductance of
                            its amplifier and from COMP to the current, its peak current limit
  ecad trace SCHEMATIC NET PAGE.kicad_sch
                            draw one signal through all sheets on a page of its own
  ecad place SCHEMATIC LIBRARY:NAME [X Y]
                            put a symbol on the first page, or all with LIBRARY:*
  ecad parts find WORDS...      look for a part in all libraries, also those inside the program
      --footprints  --project FOLDER
  ecad parts add FILE...        add parts from zips of part sites, and libraries of KiCad, Altium,
                                Eagle, EasyEDA, PADS, DipTrace, CADSTAR, P-CAD, LTspice, Sprint-Layout and gEDA
      --replace                 instead of parts with the same name
      --to FOLDER               and not to the library of your own
  ecad parts read SHEET.pdf...  make parts from data sheets alone: symbol, footprint, 3D body
      --look                    only show what was read, and what to look at
      --small-pads  --large-pads  --replace  --to FOLDER
  ecad parts get NUMBER         open the page with the data sheet of an order number, and make the
                                part as soon as you have saved the PDF
      --from FOLDER             where the browser saves, if not in the usual folder
      --link                    only show the address
      --replace  --to FOLDER
  ecad parts make NAME          make a part from its datasheet
      --pins TABLE.txt          the pin table, as copied; \"-\" reads it from the input
      --column NUMBER           which of the columns with pin numbers, if there are several
      --package TSSOP pitch=0.65 ...
                            its dimensions; ecad parts packages lists what each needs
      --footprint LIBRARY:NAME  instead of a package
      --small-pads  --large-pads  --description TEXT  --keywords WORDS  --datasheet LINK
      --reference LETTER  --replace  --to FOLDER
  ecad parts packs              packs of parts outside of the program. The search finds their parts,
                                and only what you take of them is loaded
      add ADDRESS...            https://... or a file; again for a newer one
      load NAME...              all of a pack, to work without a network
      remove NAME...
  ecad parts share FILE.pack --licence CC0-1.0
                                make a pack of your own parts for others, 3D files included
      --name TEXT  --credits TEXT  --library NAME ...  --from FOLDER
  ecad parts edit NAME          shows the pins of a symbol, and changes it. One of another library is
                            copied into your own parts first
      --pin 3 [--name EN] [--number 4] [--kind input] [--look inverted] [--side left]
              [--at X Y] [--length MM] [--hidden yes]
      --add-pin [the same]  --remove-pin 3  --swap 3 4  --arrange
      --field Datasheet https://…  --rename NAME  --try
  ecad parts pads NAME          shows the pads of a footprint, and changes it; with --new it begins an empty
                            one. One of another library is copied into your own parts first
      --pad 3 [--size W H] [--at X Y] [--angle DEG] [--number 4] [--shape oval] [--round 25]
              [--kind smd|through|hole|edge] [--hole D] [--slot W H] [--back yes] [--paste no]
              [--open no] [--mask MM] [--paste-margin MM] [--clearance MM] [--join solid]
      --add-pad [the same]  --remove-pad 3  --swap 3 4  --pad all changes every one
      --copies 7 0 1.27 [--step 1]  copies what was named last, with numbers that go on
      --count-around 1  --count-rows A1   numbers in the order of a chip, or row by row
      --line LAYER X Y X Y  --box LAYER X Y X Y  --circle LAYER X Y R  --arc LAYER X Y X Y X Y
      --area LAYER X Y X Y X Y...  --text LAYER X Y WORDS   layers: print, body, room, copper,
              mask, paste, edge or a name such as B.SilkS; --pen MM before it sets the line
      --room [MM]               draws the free room around it; --middle puts the origin in the middle
      --mount surface|through|other  --description TEXT  --keywords WORDS  --model FILE
      --rename NAME  --try
  ecad parts team               parts that several people share through a folder or git, without a server
                            and without an account. Each has a copy, so nothing waits for the others
      join FOLDER-OR-GIT-ADDRESS [--name NAME] [--as YOUR-NAME]   takes part, or starts one there
      sync [NAME...]            brings your changes to the others and theirs to you. Two changes of
                                one part are put together
      parts [WORD]              all parts: who changed them last, and which are approved
      put LIBRARY:NAME...       gives parts to the others, with footprint and 3D files
              [--replace | --both] [--to LIBRARY] [--from PROJECT-FOLDER]
      approve PART... [--note TEXT] [--no]   says that a part is good, until it is changed
      history PART              who changed what, and when; take PART VERSION goes back to one
      settle PART [--other]     decides where two people changed the same thing
      newer DESIGN [LIBRARY:NAME...] [--write]   parts of a design that are newer in the library,
                                and takes them in
      remove PART...  name YOUR-NAME  leave NAME [--even-so]   --team NAME if there are several
  ecad parts give NAME --maker WHO   checks an own part and packs it for everyone, for falkonda/parts
      [--datasheet ADDRESS] [--description TEXT] [--to FILE.zip]
  ecad parts follow             looks for new parts in that collection now
  ecad parts keep SCHEMATIC     copy the parts it uses into the project, so that it opens anywhere,
                                also in KiCad. The window does it when it saves
  ecad parts buy DESIGN         what its parts cost, who has them, and what is missing
      --boards NUMBER           for so many boards
      --fill                    give plain resistors and capacitors an order number, in the schematic
      --list FILE.csv           a list to upload at a shop
      --prices FILE ...         read what the shop made of it: CSV, XLS, XLSX or ODS
      --ask                     ask the shops you have a free key for. Only order numbers are sent
      --only SHOP               all from one shop, instead of the cheapest for each part
      --variant NAME
  ecad parts instead PART       other parts that do the same, and what is worse: with the same pins, with other
                                pins on the same land, and in another package
      --package FOOTPRINT
  ecad parts instead SCHEMATIC REFERENCE[,REFERENCE]   the same for a part of a design: each one is
                                judged by what your board gives it, and tried in the simulation
      --take NAME               put that one in: schematic, board and tracks, and check all again
      --refused                 also what fits on paper but not on this board, and why
      --prices FILE             stock and price from the list of a shop: CSV, XLS, XLSX or ODS
      --all                     try all, and not only the best
  ecad parts check FOLDER       looks for mistakes in a collection of parts, such as falkonda/parts
      --card FILE...            shows these parts, to compare them with their data sheets
  ecad parts collect FILE... --to FOLDER --maker NAME   adds parts to a collection
  ecad parts have [PART COUNT]  what you have at home, which needs not be bought
  ecad parts have used SCHEMATIC --boards NUMBER
                                take what these boards needed out of it
  ecad parts shops              the shops that can be asked, and how to get a free key
      farnell COUNTRY | tme COUNTRY | remove SHOP
  ecad make SCHEMATIC           the whole way: a board with all parts placed and connected, checked,
                                and the files for the factory
      -o BOARD  --to FOLDER     other places for them
      --layers NUMBER           so many copper layers, whatever would be best; --layers aluminium for one layer on
                                a sheet of aluminium, with the options of `ecad aluminium`
      --shape SHAPE|DRAWING     of this shape, with the options of `ecad shape`
      --seconds NUMBER          stop placing and connecting then
      --anyway                  write the files even if something is not finished
  ecad layouts SCHEMATIC        finished boards to choose from: the usual one, the smallest, the cheapest
                                to make and the coolest, each in a folder of its own
      --to FOLDER  --seconds NUMBER
      --round                   circles instead of rectangles
      --keep WHAT               what not to give up for a small board: packages, one-side, tracks,
                                layers, pads (no vias in them), through-vias (none that end inside
                                the board), or all
  ecad shape BOARD [SHAPE]      the shape of the board and its sizes, or another one for it:
                                40x30, 40x30 r3, circle 50, ring 60/20, L 60x40/30x20 bottom left
                                or from a drawing of its case, a DXF file
      -o FILE                   into another file
      --line NUMBER             which closed line of the drawing is the board
      --gap MM                  how much smaller the board is than that line
      --unit NAME               what the drawing is in, if it says it wrongly: mm, cm, m, in, mil
  ecad shape DRAWING            the closed lines of a drawing, and which are the board and its holes
  ecad fix FILE [PART WHERE...]  where you want a part, on every board made from this schematic, or on a BOARD:
                                left, right, top or bottom edge, with the millimetres from its end if
                                you like; middle; at X Y; front, back; turned ANGLE; or free
                                (X Y from the upper left corner, y down, to the origin of the footprint).
                                Or far from U1 20: so many millimetres at least between the two
                                For two rows of pins that hold one module: 25.4 from U1A, or alone
  ecad heights FILE [front MM] [back MM]
                                how tall parts may be on a side, and how tall they are. A rule area
                                named \"max 5 mm\" says it for a place
  ecad layers SCHEMATIC [NUMBER]
                                which copper layers the board should have, why, how a maker builds
                                them, and what gets worse with fewer; also of a BOARD
  ecad pattern BOARD            how evenly the LEDs of a lamp or other equal parts are spread: from one to the next, crossings of
                                strings, and from which distance a wall shows no single lights
      [D1-D12] PATTERN          spreads them anew: ring, rings 12 6, grid 6 x 3, staggered grid, row, along the edge 4,
                                even, free; with pitch 10, across 40, starts 90, turned 45, upright
      --route  --beam 60  --wall 20  -o BOARD  --json
  ecad aluminium BOARD          whether the board is on a sheet of aluminium, and what on it would touch the metal: vias, legs,
                                copper on the back, at the edge or at holes
      on | off                  makes it so: one layer of copper, thin insulation, metal; and rules that keep all that away
      --thickness 1.6  --insulation 0.1  --copper 0.035   in mm
      --conducts 1              how well the insulation passes heat on, in W/mK  --mask white  -o BOARD  --json
  ecad signals BOARD            how wide the tracks of fast signals have to be on each layer and why,
                                and which lines have to be equally long
      --set                     write it as net classes, tuning profiles and rules
      --all                     also signals that somebody chose a net class for
  ecad edge BOARD [NET...]      how clocks and other plain logic arrive: how late, how much they ring, and which
                                resistor calms them
      --rise NS --ohms OHMS     how steep and how strong the chip that sends is, if known
  ecad eye BOARD [NET...]       what each receiver sees of the fast signals, whether that is enough,
                                and what would make it better
      --speed GBIT              other than the usual speed of each kind, in Gbit/s
      --all                     each way, not only those that are too bad
  ecad ibis BOARD              which chips have a signal model of their maker (an .ibs file beside the board), what each
                                pin does by it, and who has one. `eye` and `edge` go by these files
      --take U3=FILE[:CHIP]     gives a chip a file, whatever it is called
      --pin U3.A5=MODEL         one of several settings for a pin
      --usual U3 | --again U3   back to usual values, or look for a file again
      --chips slow              the slowest chips the maker sells, or \"fast\", or \"usual\"
      --all                     each group of pins
  ecad ibis FILE [MODEL]        what is in such a file, or the numbers of one pin
  ecad noise BOARD [NET=MHZ...] which signals and regulators a test house would hear, with which cable, against
                                FCC and CE limits, and what makes them quieter. An estimate, never a pass
      --all                     each of them, not only the ten loudest
  ecad quality BOARD [OTHER...] how good the tracks are for currents and signals: supplies, ways back, pairs, lengths,
                                lines that belong together, capacitors. Several boards stand side by side
      --all                     every fault, not only the first three of each kind
  ecad returns BOARD [NET...]   where the current of a signal comes back in the copper below: the gaps it has to go
                                around, what makes them, whether that does harm, and what to do about it
      --all                     every fast signal, not only those where it does harm
  ecad pairs BOARD [NET...]     where along its way one line of a fast pair falls behind the other, and what the
                                glass in the board adds to it
      --all                     each pair, not only those with something to do
      --speed GBIT              other than the usual speed of each kind, in Gbit/s
      --mend                    make up for it right where it happens, with small teeth
      --free                    the same, also where the rules of the board don't let the lines run apart for
                                as long as the teeth are
      --zigzag                  lead them slightly across the threads of the glass, where there is room
      --turn DEGREES            or ask the factory to turn the whole board, 10 is usual, 0 takes it back
      --glass NUMBER            the glass cloth, such as 1080, if the board does not name it
      --material \"NAME GLASS\"  what the board is made of, such as \"FR408HR 1080\", and --foil hvlp for
                                smoother copper. Loss and speed then follow the maker's data
      -o FILE                   write there instead
  ecad impedance BOARD [NET|PART...]
                                whether each chip gets its current without its supply shaking: the
                                impedance of the supply from 10 kHz to 1 GHz with all capacitors and
                                copper areas, the most it should be, why it is higher, and which
                                capacitors to change or add
      --allow PERCENT           by how much supplies may shake; else 5
      --step PART=AMPS          how much current a chip changes at once; else half of its most
      --supply NET=VOLTS --load NET|PART=AMPS
                                replace a guess, as for simulate
      --spare                   also the capacitors that no chip would miss
      --all                     also every capacitor, and supplies on which all is well
      --picture FILE.svg --table FILE.csv
                                the impedance at each frequency, drawn or as numbers
      --to FILE.s1p             the same of one chip for other programs
  ecad vna BOARD                what a network analyzer would see of the antennas made of copper, and which
                                small parts match them to 50 ohms; about 20 seconds for each.
                                Of coils for NFC: henries, losses, and the capacitor that tunes them
  ecad vna BOARD U1.21 [J3.1]   what comes back from a line and what gets through to the other end
      --band 2400-2483.5        in MHz; else by the names of the parts
      --over MEASURED.s1p       lays the file of a real analyzer over it
      --picture FILE.svg        what comes back, and the Smith chart
      --to FILE.s1p             as a file that other programs read
      --antenna MAKER.s1p       what the maker of a bought antenna measured
      --chip PF                 the capacitor inside the chip of a coil
      --case MM                 a plastic lid so far above the board
      --tolerances              also with insulation that is 5 % off
      --harmonics               how well it sends the overtones of the chip, against FCC and CE limits
  ecad update SCHEMATIC BOARD   what the board needs to match its schematic
      --write                   also change the board, or make it if there is none
      --delete-extra  --by-reference  --keep-footprints  --locked-too  --as-kicad
      --no-layouts              new sheets are not laid out like equal ones that are finished, or like
                                the layout that is kept with their block
  ecad variants SCHEMATIC       the versions of a design, and what is different in each
  ecad variants SCHEMATIC NAME  make a version of this name, or change it
      --without PART...  --with PART...         parts that are not fitted, or are
      --set PART FIELD=VALUE...  --same PART...  another value, or no difference any more
      --about TEXT  --like NAME  --rename NEW  --delete
      The commands draw, erc, drc, simulate and fab take --variant NAME.
  ecad fill BOARD [-o FILE]     pour the copper of all zones anew, and make the teardrops
      --only AREA...            only these areas, by name, net, layer or NET@LAYER. Others keep their
                                copper, but for those that must make room
  ecad teardrops BOARD          where tracks get wider towards pads and vias, so that they don't tear off
                                there: how many there are, and what wants some
  ecad teardrops BOARD on|off [PART|U1.3|NET...]
                                for the whole board and all that comes later, or only for these
      --only pads,vias,tracks   leave the others as they are; tracks is where a track gets wider
      --curved  --straight      the shape of the sides
      --length %  --width %     of the size of the pad or via; usual are 50 and 100
      --longest MM  --widest MM never more than this; 0 for no limit
      -o FILE                   save it there
  ecad drc BOARD                find what breaks the design rules, and what differs from the
                                schematic next to it
      --errors  --no-schematic  leave out warnings, or the schematic
      --all  --json             add what the project hides and what was accepted; print for programs
      --accept NAME... --why REASON  --object NAME...
                                decide that findings are fine, or that they are not after all;
                                NAME is in brackets behind each, or a kind for all of that kind
      --hide KIND...  --show KIND...  decide which kinds matter in this project
      --move PART X Y [ANGLE]   only tell what would be in the way of a part if it were there, in mm;
                                give several to move them together
  ecad fab BOARD FOLDER         Gerbers, drill files, part positions and test points for making a
                                board; for JLCPCB also its own parts list and places, by the LCSC numbers of the parts
      --drill-origin            measure from the board's drill and place origin
      --columns MPN,Tolerance   these fields of the parts as further columns of the list of positions. The project
                                keeps them, also for the window; `none` takes them out
  ecad panel BOARD FOLDER       several boards on one sheet with all files for the factory. How many, and
                                whether grooves or bridges hold them, is chosen and explained
      --across N  --down N      how many beside and below each other
      --with BOARD              another board on the same sheet; give several. All are packed close together
      --count N  --turned  --upright    how many of the board named last, and which way it lies
      --score  --tabs           grooves (V-cut) to break along, or small bridges with holes
      --uncut                   nothing is cut, only lines are printed to saw along
      --no-rails                without strips at the edges for the machine that puts parts on
                                Without options it is as chosen in the window (BOARD's .ecad_panel)
  ecad product FILE             several boards that are one product: how they are joined, and what is wrong
                                between them. FILE ends in .ecad_product; each board stays a project of its own
      new PROJECT...            makes FILE of these boards and joins the plugs that clearly belong together
      add PROJECT... [--name NAME]    remove BOARD    rename BOARD NAME
      begin NAME Main.J3...     makes a new board that goes onto these plugs, or to them with a cable: with the
                                plugs that fit, their nets, and at the right places  [--same-size] [--small]
      join Main.J3 Eye.J1       joins two plugs. How is chosen, or say --plugged or --cable MM
          --wire MM2  --pins 1=2,2=1  --by-name    copper of a wire, which pins, or the pins by their names
      cut Main.J3               takes a connection out
      suggest [--join]          plugs that seem to belong together
      pins Main.J3              what each pin meets, and the wires as they are cut
      branch Main.J3 Foot.J1    leads the cable at the first plug to one more board; pins go by the names of their
                                nets, or say --pins 1=1,2=2  [--cable MM]
      bundle PLUG PLUG...       ties the cables at these plugs into one that branches, and keeps their lengths
          --ways Main.J3:A=150,A:Eye.J1=50    every way yourself  [--name NAME] [--bare: no sleeve] [--sleeve]
      way Main.J3 A MM          how long one way of a bundle is, from a plug or a branch to the next
      unbundle NAME|PLUG        unties a bundle, or takes one cable out of it
      length PLUG MM            how long a cable is
      colour PLUG PIN CODE      the colour of a wire: RD, WHBK for white with a black stripe, or auto
      drawing OUT.pdf|.svg [PLUG|NAME...]    all cables, or only some, drawn for whoever makes them
      follow NET                where a net goes on over all boards
      fix [N...]                puts right what a cable can, all or by the numbers of the findings
      accept N...               says that findings are fine; --not that they are not after all
      together                  where each board stands in the case, and what is in the way of something else
      step OUT.step             all boards as they stand, with their parts and cables, for whoever draws the case
      gap Main.J3 MM|usual      how far apart two boards are that are plugged together
      put BOARD X,Y,Z [--turn DEGREES] [--over]    puts a board somewhere, or with free where its plugs want it
      make FOLDER               files for the factory of each board, one parts list, tables and drawings of the cables
      --json                    for programs
  ecad array BOARD circle PART...   parts in a circle, as LEDs of a clock. D1-D12 are all from the one to the other
      --radius MM  --center X Y   --first DEGREES  --over 180   from the top clockwise; --upright doesn't turn them
  ecad array BOARD grid PART...     in rows, as keys or pixels: --columns N  --step X [Y]
  ecad keyboard BOARD LAYOUT.json   switches and their diodes go where a file of keyboard-layout-editor, VIA or QMK says.
                                The first switch stays, and if its diode was placed beside it, all others lie alike;
                                --pitch MM  --leave-diodes  --try
  ecad line-up BOARD|SCHEMATIC HOW PART...
                                lines parts up or spreads them evenly, with their tracks or wires. HOW is left,
                                right, top, bottom, column (middles one below the other), row (beside each
                                other), across or down (the same gaps), or grid (each to its next point, 0.5 mm
                                on boards and 1.27 mm on pages; all instead of names takes every part).
                                Locked parts stay, and the others go by them
      --grid MM                 how wide the grid is
      --leave-tracks  --try     leave tracks and wires where they are, only tell what would move
      --anyway                  also if a track finds no way, or a part would lie on another
  ecad repeat BOARD             circuits that are there several times, such as equal channels
  ecad repeat BOARD PART...     lays all others out like the finished one that this part is in: parts,
                                tracks, vias and areas. Several parts are a circuit of your own
      --to PART...              only the copies that these parts are in
      --row  --column  --here   where they go, if not where it is best: beside it, below it, or right
                                where they stand
      --try                     only tell what would happen
  ecad replace SCHEMATIC|BOARD WHAT WITH
                                find and replace on all sheets, or in the texts of a board. Shows what would change
      --write                   replace it
      --in nets,values          only in nets, values, names (of parts), fields or texts
      --case  --whole           capital letters count, only where nothing stands beside it
      --anyway                  also where nets would be joined, or a name is taken
  ecad table SCHEMATIC [OUT.csv]
                                all parts with their fields as a table for a spreadsheet, alike ones on one line
      --each                    a line for each part
      --from CHANGED.csv        what a changed table would change in the schematic. --write changes it
  ecad pins BOARD [CHIP]        better pins for the processor, so that tracks get short and don't cross: what
                                moves, what stays and why. The schematic lies next to the board
      --write                   change the schematic and the board, and write pins.h and pins.py for the program
      --code                    only write the pins as they are for the program
      --keep 3,4  --free 7      pins that stay, and pins that may move although the schematic does not tell
      --routed-too              also nets that have tracks already; those tracks go
  ecad program SCHEMATIC [LANGUAGE...]
                                the first program for the board: each pin of the processor with its name from the
                                net and what it does, the addresses of the chips, and a loop that tries each part
                                once. LANGUAGE is arduino, micropython, rust, zephyr (an overlay) or all; without
                                one it only shows what it found. A pin that can't do what its net asks for is told
                                and not written. Called again after a change of the schematic, it writes only what
                                comes from there, never what you wrote
      --chip U3                 this processor, if there are several
      --out FOLDER              instead of the folder firmware beside the schematic
  ecad swap BOARD [A B]         swaps gates, lines of a buffer, inputs, resistors in one case and pins of an FPGA
                                that do the same, so that tracks get short. With A and B just these two, such
                                as U3A U3C, or U5.3 U5.4
      --write                   change the schematic and the board, and write the pins of an FPGA for its program
      --keep U3,U4              parts that stay as they are
      --same U5:1,2,3           these pins do the same, which nothing here knows
      --routed-too              also nets that have tracks already; those tracks go
  ecad probes BOARD             which nets needles reach to test the finished board, why not the others, and places
                                for new spots; for a frame of needles that touches the back
      --write  -o FILE          put the new spots on the board, with their tracks and vias; into another file
      --list FILE.csv           all needles with their places, for whoever builds the frame
      --flying                  for a machine with a few needles that fly
      --side back|front|both    the sides that needles touch
      --none-new                only what is there; or --track MM for the longest new track
      --pad --new --apart --to-part --to-edge MM   other distances, as the test house wants them
      --without NET,NET         nets that need no needle
  ecad cost BOARD               what makes the board and putting its parts on dearer than they need to be, and changes that
                                all checks and the simulation prove to do no harm
      --change holes|vias|size|names|values|all   try this; may be given several times
      --write                   keep it, in the board and its schematic
      -o FILE                   put the changed board into another file and leave both as they are
      --keep R5,R6              the values of these parts stay
      --factory NAME            go by this one: JLCPCB, PCBWay, OSH Park, AISLER
      --price side=40           what your factory wants for one order: kind, side, hand, joint, holes, fine, vias, size,
                                layers, or currency=euros
      --save-prices             remember these for all boards
  ecad frame BOARD [FOLDER]     a frame to print at home that tests finished boards: plate for the needles, lid, wiring
                                list, and the program for a Raspberry Pi Pico that says good or bad
      --front                   needles at the front instead of the back
      --needles short|long      cheap ones with 2.65 mm of way, or longer ones for boards with tall pins
      --wider MM                holes for the sleeves so much wider, as printers make them too narrow (0.2)
      --without NET,NET         nets that get no needle
      --programmed              the chips have their programs already, so their pins are told and not judged
      --supply NET=V            what somebody feeds the board with
      --settles SECONDS         how long a board needs after switching on (0.5)
      --all                     all faults that it does not find
  ecad backdrill BOARD [NET...] ends of plated holes that harm fast signals, and drilling them out with a wider
                                drill from outside; or those of these nets
      --write  -o FILE          put it on the board, instead of what was there; into another file
      --speed GBIT              of the quick serial lines, or of the nets that are named
      --wider --apart --spare MM   how much wider the drill is, how far from other copper, and how much must lie
                                between its end and the layer that stays (0.2, 0.2 and 0.15)
      --all                     also where the calculated signal gets no better by it
      --none                    no hole is drilled back any more
  ecad balance BOARD            how evenly the copper lies on each layer, and dots of copper where it is missing, so
                                that it gets equally thick everywhere and the board stays flat
      --write  -o FILE          put the dots on the board, instead of earlier ones; into another file
      --layers F.Cu,B.Cu        these layers, else those that need it
      --goal 45                 how much of a layer to cover, in %
      --size MM  --apart MM     how wide a dot is, and how far from everything else (1 and 0.5)
      --drawn                   each dot drawn, also for KiCad 11. Older boards always get them so
  ecad roles BOARD [SCHEMATIC]  what the parts and nets are for, and what belongs together
  ecad advice BOARD             tips about signals, power and noise
  ecad names BOARD              printed names that are wrong, missing, twice or beside another part,
                                and marks for pin 1 and polarity at the wrong pin
      --fix  -o FILE            correct what has one right answer; into another file
  ecad names BOARD print [WHICH] [-o FILE]
                                choose which names are printed: auto (those of small resistors and
                                capacitors only where nearly all have room), all, larger (no small
                                parts) or none. Names keep off pads, vias and each other
  ecad names FILE PART always|never|auto
                                the same for one part, on a board or in the schematic
  ecad why BOARD                what could be better on parts, tracks and vias, and why, and how many
                                are fine
  ecad why BOARD PLACE...       why the things there are as they are: what they join or serve, why
                                they go that way, and why this wide; as in R5, 120.5,80 or a net
  ecad arrange BOARD [-o FILE]  find the best places for the parts
      --route                   also route the best few, and take the one that comes out best;
                                without -o it goes to BOARD-arranged.kicad_pcb
      --seconds NUMBER          stop routing then
      --why                     say for each part why it goes there
      --all                     also move connectors and holes that are on the board
      --both-sides  --count LAYOUTS  --effort TIMES  --seed NUMBER
      --layers NUMBER           so many copper layers for a new board, whatever would be best
  ecad judge BOARD [OTHER...]   points for the places of the parts, as an engineer would give them who looks
                                over the board, and what could be better; who placed them does not matter
      --all                     every remark, not only the worst
      --json                    for other programs
  ecad distances BOARD          what has to stand away from what, how far and why, such as a filter from its
                                converter or a coil from an antenna, and what it costs if it is too near
      --json                    for other programs
  ecad mask BOARD COLOR [-o FILE]
                                the colour of the solder mask: green, red, yellow, blue, white,
                                black, purple, or your own as #RRGGBB
  ecad diff OLD NEW             what is different between two boards or two schematics, in words
                                Also Gerber files or ODB++, with others or with a board: every layer and all holes,
                                to 0.005 mm. A folder, a packed file, or one of the files
  ecad diff FILE                what is different since the last commit of git, or else since the last save
      --git v1.0                since this commit, tag or branch
      --back 3                  since the third of the earlier versions (ecad earlier)
      --all                     also what only looks different, such as a part that moved on its page
      --does                    also what the new board does differently, powered up in simulation: volts, currents,
                                start, lights, heat, noise and fast signals. --supply NET=VOLTS, --load NET|PART=AMPS,
                                --around CELSIUS and --wind M/S tell what it can't know, for both
      --json                    for other programs
  ecad merge BEFORE MINE THEIRS puts what two people changed into MINE, and says where they disagree
      -o FILE                   into this file instead
      --theirs                  where both changed the same, take theirs
  ecad merge --git              from now on git merges boards and schematics of this repository like this
  ecad remarks PROJECT          what people have to say about the design, and what is open. It is in NAME.remarks,
                                which git can merge
      --open                    only what is open; fails if there is something
      add \"TEXT\" --at R5         a remark at a part or a place (--at 10,20, with --back or --page NAME)
      answer 3 \"TEXT\"           and: done 3, open 3, remove 3. --by NAME if not under your name in git
  ecad review PROJECT           the list to go through before the board is made; fails while something is open
      ok 1 2  skip 3            looked at and right; doesn't apply here
      wrong 4 \"WHY\"  clear 4     not right, and not looked at after all
      add \"TEXT\"  remove 19      a point of your own, --schematic if it is not for the board
  ecad earlier FILE             the versions from before a board or a schematic was saved over
  ecad earlier FILE --back N    go back to one of them; the one of now is kept too
  ecad upgrade                  put the newest version of Falkonda in place of this one
      --look                    only tell what is new
      --back                    go back to the version before
  ecad repair BOARD [-o FILE]   repair what breaks the design rules, where tracks and vias can do
                                that, and tell what stays and why. No repair causes a new mistake
      --try                     only tell what it would do
      --seconds NUMBER          stop then, with what is good so far
  ecad solder BOARD             which small parts would stand up or sit crooked in the oven, as one pad warms
                                slower than the other or gets more paste, and how fast the oven may be
      --ramp NUMBER             how fast it warms the board, in degrees a second; 3 if not said, the most that is
                                usual
      --all                     every small part, and holes in pads
      --fix PART...|all [-o FILE]
                                change bridges, tracks or paste so that they stay. Nothing else gets worse
  ecad dsn BOARD [OUT.dsn]      the board for another autorouter such as Freerouting (Specctra DSN)
  ecad ses BOARD FILE.ses [-o FILE]
                                its tracks back onto the board, in the place of those that are not locked
  ecad route BOARD [-o FILE]    make all connections that are missing, and pour the zones
      --again                   take the old tracks off first, but for locked ones
      --seconds NUMBER          stop then, with what is good so far
      --cores NUMBER            use only so many processor cores
                                what you want of it, if anything; names are those of nets or net
                                classes, with commas between them, and * and ? in them:
      --only NETS  --parts PARTS  --area X,Y,X,Y
                                only these nets, what these parts need, or what is in an area
      --first NETS  --skip NETS
                                lay these before all others; leave these for you
      --layers \"NETS: LAYERS\"  keep them on these layers, but for the way out of their pads, as in
                                \"SPI*: B.Cu; CLK: In1.Cu In2.Cu\"
      --no-vias NETS            keep them on one layer
      --ways \"F.Cu across, B.Cu down\"
                                how most tracks of a layer should run
      --via-price MM            how much further tracks go to save a via, 3 if left out
      --vias-in-pads yes        vias may stand in small pads where that saves room; the factory has
                                to fill and cap them
      --widths \"NETS: MM\"       how wide these tracks are where there is room, as in
                                \"+24V: 1 mm; LED*: 0.8 mm\"; with --again, those that were wider
                                than usual stay so without this
      --ground-vias no          none that only join the ground areas of all layers
      --pairs-apart CAN*        pairs whose lines need not lie side by side
      --lengths no              leaves the lengths of fast signals as they come out
      --short-vias \"no\"         all vias go through the whole board. Without it, blind, buried and
                                laser vias are used where they clearly help and can be made. Also
                                \"most 2\", \"at U1 U3\" or \"in 10 20 40 50\" (two corners in mm), or
                                several of these with ; between them
      --supply-areas no         no areas of copper around the pads and tracks of supplies on the outer
                                layers
      --alike no                circuits that stand alike need not have the same tracks. Without it, the
                                others get those of the best one, or of the one you routed by hand
      --gaps-through MM         gaps from so many millimetres on hold through all layers, 4 if left
                                out; \"no\" is on the same layer only
      --save                    keep all this in the project, for the next time and the window
      --no-wishes               without what the project holds, this time
      --costs                   lay it a second time without your wishes, to say what they cost;
                                done by itself where laying takes less than 20 s
  ecad rules BOARD              track widths, gaps, vias, net classes and limits, and which board
                                houses can make them; the router and the check go by them
      NAME=VALUE...             change some, in millimetres, as in track=0.15 gap=0.15 edge=0.3;
                                for a net class Motor.track=1.5 Motor.nets=\"OUT*,+24V\" Motor.color=#ff8800
      factory=NAME              take the limits of JLCPCB, PCBWay, \"OSH Park\" or AISLER
      --remove CLASS            its nets are as all others then
  ecad track BOARD FROM TO...   lay a track between pads and points such as U1.3 and 120.5,80, and
                                push others aside; \"via\" after a point changes sides there, or
                                goes to the layer that follows, as in 120.5,80 via In2.Cu
      --pair  --single          both lines of a differential pair, or only one; if left out, both
                                where they start next to each other
      --together                also all tracks beside it that go to the same part, side by side
      --with U1.4,U1.5          also tracks from these pads, side by side
      --width MM  --gap MM      other sizes than the signal or current needs
      --one-width               don't get narrower at pads that are smaller than the track
      --layer NAME              where to start if the first pad goes through the board
      --around                  don't push anything
      --curved [MM]             with round corners, of this radius if there is room
      --short-vias              vias end at the next layer for tracks, or at the one that is named, as
                                blind, buried or laser vias; the board costs more
      -o FILE  --try            save it there, or nothing
  ecad along BOARD FROM POINT... TO  lay tracks for all that connects two parts along a rough line,
                                as in U1 20,8 40,8 J1, side by side, and push others aside. From
                                a pad such as U1.3 or several such as U1.3,U1.4 only for those.
                                \"via\" after a point changes the layer, as for tracks. Supplies and
                                grounds are left out
      --layer NAME              where the line starts, the front if left out
      --near MM                 how far from the line does not matter, 1 if left out
      --width MM                another width than the signals or currents need
      --same-layer              leave open what has no way on the layers of the line
      --curved [MM]             with round corners, one around the other
      --around                  don't push anything
      -o FILE  --try            save it there, or nothing
  ecad curve BOARD              make the corners of all tracks round, as large as there is room for: tracks side by
                                side bend around one middle. Or only of some:
      SIGNAL  U1.3  X,Y         a signal by its name or one of its pads, or the track at a point
      --radius MM               2 mm or three times the width if left out
      --layer NAME              only on this layer
      --sharp                   the other way round: arcs become corners again
      -o FILE  --try            save it there, or nothing
  ecad measure BOARD            write the sizes of the board on it, with arrows: how wide and high it is, and
                                where its screw holes are from the lower left corner. Or:
      --between U1.3 120.5,80   how far two pads or points are apart; --way across|down|straight, and
              [--beside MM]     how far beside them the line is, below zero above or to the left
      --radius X,Y              of the circle, arc or round hole there
      --note X,Y X,Y WORDS      words at the second place, with an arrow to the first
      --board  --no-holes       the board again, beside the others, and without its holes
      --units mm|inch|mil  --digits 3  --height MM --layer notes   how they are written
      -o FILE  --try            save it there, or nothing
  ecad keep-out BOARD           the areas that forbid something
  ecad keep-out BOARD X,Y X,Y [X,Y...]   keep an area free: two corners across, or all of them
      --no tracks,vias,copper   what is forbidden there: these three if left out; also pads, parts
      --layer F.Cu,B.Cu         only on these layers, all copper layers if left out
      --name NAME  -o FILE  --try
      --from User.1 --room MM   makes such areas out of all that is drawn on a layer, with room around the lines
  ecad track-ends BOARD square|round NET|X,Y|all...   tracks that end square instead of round, where nothing goes on
  ecad track-mask BOARD open|closed NET|X,Y|all...   bare copper over tracks: it takes solder, and carries more
  ecad slot BOARD X,Y X,Y       a long hole through the board, 1 mm wide or --width MM; --plated NET puts metal inside.
                                Without places it lists those there are
  ecad push-aside BOARD PART... parts that lie on these go to the nearest free place, with their tracks, and push others
                                in turn; --leave-tracks, --try
  ecad body BOARD FILE X,Y      a 3D model that belongs to no part, such as a screw or a display: a STEP or VRML file, kept
                                inside of the board. Without a file it lists those there are
      --rise MM  --turn X,Y     how far over the board, and turned around x and y; --angle DEGREES, --back
  ecad flex BOARD               what of the board bends and how, what would break or can't be made, and what is in
                                the way when it is folded. Or:
      whole                     the whole board becomes flexible; --thickness 0.11|0.12|0.2
      area X,Y X,Y [X,Y...]     a flexible area in a rigid board: two corners across, or all of them
           [--layers In1.Cu,In2.Cu]   the copper layers that go on through it, the two in the middle if left out
           --hatched | --solid        crossed lines instead of solid copper, which bend more easily
      bend X,Y [X,Y]            a bend there, straight across the flexible part or along the line of two points
           --angle 90  --up|--down  --radius MM  --moves   the radius that is good if left out; --moves if it bends
                                again and again, and not only once when it is put together
           --hatched | --solid        the same for the copper of this bend alone
      tracks ['Bend 1'...]      lay the tracks over a bend, or through a flexible part, anew: straight across,
                                beside those of the other layers and round where they turn; all if left out
      stiffener J1              a plate under a part, or X,Y X,Y [X,Y...] with --side front|back
           --of fr4|polyimide|steel|aluminium  --thickness MM
      change 'Bend 1' ...       with the options above
      remove 'Bend 1' ...       take out areas, bends and stiffeners
      fix [NUMBER...]           put right what the list says can be put right
      -o FILE  --json
  ecad vias BOARD beside NET... rows of vias on both sides of tracks, or: edge  inside the edge of the board;
                                along X,Y X,Y...  on a line; in X,Y X,Y...  all over an area
      --net GND                 which net they are on, ground if left out
      --apart MM | --up-to GHZ  how far apart, or for which frequency they are a wall
      --gap MM  --via 0.6/0.3   how far from the tracks or the edge, and their size and hole
      -o FILE  --try            save it there, or nothing
  ecad drag BOARD FROM TO       drag the track or via at a point, as in 120.5,80 120.5,82, and
                                push others aside; or 120.5,80 by 0,2. Its ends stay connected
      --with POINT              and this one too, which keeps its distance; can be repeated
      --single                  only one line of a differential pair, not both
      --layer NAME              if there are tracks on several layers
      --around                  don't push anything
      --far                     as far as there is room, if there is none at the end
      -o FILE  --try            save it there, or nothing
  ecad move BOARD PART... to X,Y  move a part, or several that keep their distances, with its
                                tracks, and push others aside; or by X,Y. Says what has no room
      --turn DEGREES  --flip    turn it too, or take it to the other side; alone also in its place
      --around                  don't push anything
      --curved [MM]             new tracks get round corners; round ones stay so by themselves
      --anyway                  also if a track has no room or something gets too close
      -o FILE  --try            save it there, or nothing
  ecad fanout BOARD PART...     lead all pads of a chip out, or only some, such as U1.A3: supplies
                                down to the copper that fills a layer, the rest past the last pads.
                                Says what has no way out, why, and what would help
      --layers F.Cu,In2.Cu      tracks only there; if left out, on all that are no planes
      --width MM  --via D/HOLE  other sizes than what fits best, such as --via 0.45/0.2
      --in-pads                 vias may stand in the pads; the factory has to fill and cap them
      --beyond MM               how far tracks go past the last pads
      -o FILE  --try            save it there, or nothing
  ecad tune BOARD [NET...]      make tracks as long as the rules of the board and its fast pairs
                                need, or only those nets, all as long as the longest of them.
                                Names may have * and ?, and leave out the sheet and bus, as in \"DQ?\"
      --to MM                   this long, not as the longest
      --shape NAME              accordion, trombone or sawtooth; if left out, what fits best
      --height MM  --space MM   how far from the track, and between two legs of a shape
      --chamfer                 cut corners, not round ones
      --again                   take off the shapes that are there first, also good ones
      --list                    only say how long they are
      -o FILE  --try            save it there, or nothing
  ecad intent BOARD             what each net carries: USB, clocks, supplies and their currents
  ecad widths BOARD [--gap MM]  the layer stack, and track widths for usual impedances
  ecad script FILE SCRIPT       read and change a board or a schematic with a script; \"-\" reads
                            it from the input
      -o FILE  save a board there       --try  save nothing
  ecad script --guide [--sheets]
                            how to write scripts for boards or schematics, also for a
                            language model
  ecad show FILE                show a schematic or a board in the window of Falkonda, which then
                            goes along with each change that a command writes to the file
  ecad serve [FILE]             a server through which a language model works on a board or a
                            schematic (MCP). Without a file, or with one that is open in a window
                            that lets an AI in, it works there and you see each step
  ecad skill                for an AI: how to make boards with these commands, on one page
      --install             tells the AI programs on this computer of it: Claude Code, Codex,
                            Gemini CLI, Cursor; --remove takes that back
  ecad notices              whose work is in this program, and under which licences
";

type Outcome = Result<ExitCode, Box<dyn std::error::Error>>;

/// Who reads what we print may stop early, such as `head`. That is no fault of ours.
fn end_with_the_reader() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |what| {
        let text = what.payload_as_str().unwrap_or_default();
        if text.starts_with("failed printing to std") && text.contains("Broken pipe") {
            std::process::exit(0);
        }
        usual(what);
    }));
}

/// Does what the words after the name of the program say.
pub fn run() -> ExitCode {
    end_with_the_reader();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Work of many minutes must not end at a folder that is not there.
    if let Some(folder) = args.windows(2).find(|w| w[0] == "-o").and_then(|w| std::path::Path::new(w[1]).parent()) {
        if let Err(e) = std::fs::create_dir_all(folder) {
            eprintln!("{}: {e}", folder.display());
            return ExitCode::from(2);
        }
    }
    let outcome: Outcome = match args.as_slice() {
        ["roundtrip", "-v", paths @ ..] if !paths.is_empty() => roundtrip::run(paths, true),
        ["roundtrip", paths @ ..] if !paths.is_empty() => roundtrip::run(paths, false),
        ["info", paths @ ..] if !paths.is_empty() => info::run(paths),
        ["import", words @ ..] if !words.is_empty() => import::run(words),
        ["convert", files @ ..] if !files.is_empty() => convert::run(files),
        ["new", path, options @ ..] => new::run(path, options),
        ["netlist", schematic] => netlist::run(schematic),
        ["first", board, options @ ..] => first::run(board, options),
        ["ages", board, options @ ..] => ages::run(board, options),
        ["battery", board, options @ ..] => battery::run(board, options),
        ["cracks", board, options @ ..] => cracks::run(board, options),
        ["coil", words @ ..] if !words.is_empty() => wind::run(words),
        ["exact", board, options @ ..] => exact::run(board, options),
        ["conducted", board, options @ ..] => conducted::run(board, options),
        ["shocks", board, options @ ..] => shocks::run(board, options),
        ["broken", board, options @ ..] => broken::run(board, options),
        ["cycle", board, options @ ..] => cycle::run(board, options),
        ["misuse", board, options @ ..] => misuse::run(board, options),
        ["simulate", board, options @ ..] if board.ends_with(".kicad_pcb") => bench::run(board, options),
        ["simulate", file, options @ ..] if simulate::is_netlist(file) => {
            simulate::run_netlist(file, options)
        }
        ["simulate", schematic, options @ ..] => simulate::run(schematic, options),
        ["live", board, words @ ..] => live::run(board, words),
        ["measured", file, options @ ..] => measured::run(file, options),
        ["erc", schematic, options @ ..] => erc::run(schematic, options),
        ["number", schematic, options @ ..] => number::run(schematic, options),
        ["place", schematic, id, place @ ..] => place::run(schematic, id, place),
        ["parts", what, words @ ..] => parts::run(what, words),
        ["variants", schematic, words @ ..] => variants::run(schematic, words),
        ["print", file, out, options @ ..] => print::run(file, out, options),
        ["ipc2581", file, out, options @ ..] => exchange::ipc2581(file, out, options),
        ["panel", file, folder, options @ ..] => panel::run(file, folder, options),
        ["product", file, words @ ..] => product::run(file, words),
        ["line-up", file, options @ ..] => line_up::run(file, options),
        ["array", file, how, options @ ..] => line_up::array(file, how, options),
        ["keyboard", file, layout, options @ ..] => keyboard::run(file, layout, options),
        ["replace", file, options @ ..] => replace::run(file, options),
        ["table", file, options @ ..] => table::run(file, options),
        ["pins", file, options @ ..] => pins::run(file, options),
        ["program", file, options @ ..] => program::run(file, options),
        ["probes", file, options @ ..] => probes::run(file, options),
        ["frame", file, options @ ..] => frame::run(file, options),
        ["backdrill", file, options @ ..] => backdrill::run(file, options),
        ["cost", file, options @ ..] => cost::run(file, options),
        ["balance", file, options @ ..] => balance::run(file, options),
        ["swap", file, options @ ..] => swap::run(file, options),
        ["factory", file] => suits::run(file, None),
        ["factory", file, name] => suits::run(file, Some(name)),
        ["odb", file, out, options @ ..] => exchange::odb(file, out, options),
        ["build", file, words @ ..] => build::run(file, words),
        ["drawing", file, words @ ..] => drawing::run(file, words),
        ["step", file, out, options @ ..] => step::run(file, out, options),
        ["remarks", file, words @ ..] => remarks::run(file, words),
        ["review", file, words @ ..] => remarks::review(file, words),
        ["pdf3d", file, out, options @ ..] => pdf3d::run(pdf3d::To::Pdf, file, out, options),
        ["art", first, second, options @ ..] => art::run(first, second, options),
        ["label", file, text, options @ ..] => art::label(file, text, options),
        ["code", file, text, options @ ..] => art::code(file, text, options),
        ["photo", file, out, options @ ..] => pdf3d::run(pdf3d::To::Photo, file, out, options),
        ["pinout", file, out, options @ ..] => pinout::run(file, out, options),
        ["stencil", file, out, options @ ..] => stencil::run(file, out, options),
        ["dsn", file, words @ ..] => specctra::out(file, words),
        ["ses", file, words @ ..] => specctra::back(file, words),
        ["glb", file, out, options @ ..] => pdf3d::run(pdf3d::To::Gltf, file, out, options),
        ["board-view", file, out] => view::run(file, out),
        ["etch", file, out, options @ ..] => etch::run(file, out, options),
        ["mill", file, options @ ..] => mill::run(file, options),
        ["make", schematic, options @ ..] => make::run(schematic, options),
        ["fix", file, options @ ..] => fix::run(file, options),
        ["heights", file, options @ ..] => fix::heights(file, options),
        ["layouts", schematic, options @ ..] => layouts::run(schematic, options),
        ["layers", path, options @ ..] => layers::run(path, options),
        ["aluminium" | "aluminum", board, words @ ..] => metal::run(board, words),
        ["pattern", board, words @ ..] => pattern::run(board, words),
        ["signals", board, options @ ..] => signals::run(board, options),
        ["ibis", path, options @ ..] => ibis::run(path, options),
        ["edge", board, options @ ..] => edge::run(board, options),
        ["eye", board, options @ ..] => eye::run(board, options),
        ["impedance", board, options @ ..] => impedance::run(board, options),
        ["noise", board, options @ ..] => noise::run(board, options),
        ["quality", words @ ..] => quality::run(words),
        ["returns", board, nets @ ..] => returns::run(board, nets),
        ["pairs", board, options @ ..] => pairs::run(board, options),
        ["vna", board, options @ ..] => vna::run(board, options),
        ["update", schematic, board, options @ ..] => update::run(schematic, board, options),
        ["fill", board, options @ ..] => fill::run(board, options),
        ["teardrops", board, options @ ..] => teardrops::run(board, options),
        ["drc", board, options @ ..] => drc::run(board, options),
        ["fab", board, folder, options @ ..] => fab::run(board, folder, options),
        ["roles", board, options @ ..] => roles::run(board, options),
        ["advice", board] => advice::run(board),
        ["shape", board, options @ ..] => shape::run(board, options),
        ["names", board, options @ ..] => names::run(board, options),
        ["why", board, places @ ..] => why::run(board, places),
        ["arrange", board, options @ ..] => arrange::run(board, options),
        ["judge", options @ ..] => judge::run(options),
        ["distances", board, options @ ..] => distances::run(board, options),
        ["mask", board, color, options @ ..] => mask::run(board, color, options),
        ["repair", board, options @ ..] => repair::run(board, options),
        ["case", board, options @ ..] => case::run(board, options),
        ["web", file, options @ ..] => web::run(file, options),
        ["solder", board, options @ ..] => solder::run(board, options),
        ["diff", file, options @ ..] => diff::run(file, options),
        ["merge", options @ ..] => merge::run(options),
        ["earlier", file, options @ ..] => earlier::run(file, options),
        ["upgrade", options @ ..] => upgrade::run(options),
        ["route", words @ ..] if !words.is_empty() => route::run(words),
        ["rules", board, words @ ..] => rules::run(board, words),
        ["track", board, words @ ..] => track::run(board, words),
        ["measure", board, words @ ..] => measure::run(board, words),
        ["keep-out", board, words @ ..] => keep_out::run(board, words),
        ["track-ends", board, words @ ..] => track_ends::run(board, words),
        ["track-mask", board, words @ ..] => track_mask::run(board, words),
        ["slot", board, words @ ..] => slot::run(board, words),
        ["flex", board, words @ ..] => flex::run(board, words),
        ["along", board, words @ ..] => along::run(board, words),
        ["curve", board, words @ ..] => curve::run(board, words),
        ["drag", board, words @ ..] => drag::run(board, words),
        ["move", board, words @ ..] => shift::run(board, words),
        ["vias", board, words @ ..] => vias::run(board, words),
        ["fanout", board, words @ ..] => fanout::run(board, words),
        ["tune", board, words @ ..] => tune::run(board, words),
        ["intent", board] => intent::run(board),
        ["widths", board, options @ ..] => widths::run(board, options),
        ["script", "--guide"] => {
            print!("{}", ecad_script::GUIDE);
            Ok(ExitCode::SUCCESS)
        }
        ["script", "--guide", "--sheets"] => {
            print!("{}", ecad_script::SHEET_GUIDE);
            Ok(ExitCode::SUCCESS)
        }
        ["speed", ..] => Err("this is about the window, which this small download has not. Get Falkonda itself: its command `ecad` can do it".into()),
        ["script", board, script, options @ ..] => script::run(board, script, options),
        ["tidy", schematic, options @ ..] => tidy::run(schematic, options),
        ["around", schematic, words @ ..] => around::run(schematic, words),
        ["model", schematic, part, words @ ..] => model::run(schematic, part, words),
        ["feed", schematic] => feed::run(schematic, false),
        ["feed", schematic, "--add"] => feed::run(schematic, true),
        ["bus", names @ ..] if !names.is_empty() => {
            for name in names {
                println!("{}", ecad_project::spell_out(name).unwrap_or_else(|| (*name).to_owned()));
            }
            Ok(ExitCode::SUCCESS)
        }
        ["push-aside", board, words @ ..] if !words.is_empty() => line_up::push(board, words),
        ["sheets", schematic, words @ ..] => sheets::run(schematic, words),
        ["body", board, words @ ..] => body::run(board, words),
        ["tie", schematic, words @ ..] => tie::run(schematic, words),
        ["label-pins", schematic, words @ ..] => stubs::run(schematic, words),
        ["pair", schematic, plus, minus] => pair::run(schematic, plus, minus, None),
        ["pair", schematic, plus, minus, name] => pair::run(schematic, plus, minus, Some(name)),
        ["join", schematic, a, b, words @ ..] => join::run(schematic, a, b, words),
        ["block", words @ ..] => block::run(words),
        ["supply", words @ ..] => supply::run(words),
        ["repeat", file, options @ ..] => repeat::run(file, options),
        ["mistakes", schematic] => mistakes::run(schematic),
        ["trace", schematic, net, page] => trace::run(schematic, net, page),
        ["show", file] => serve::show(file),
        ["serve"] => serve::run_in_window(),
        ["serve", file] => serve::run(file),
        ["skill", words @ ..] => skill::run(words),
        ["draw", board, picture, options @ ..] => draw::run(board, picture, options),
        ["notices"] => {
            print!("{}", include_str!("../../../NOTICES.txt"));
            Ok(ExitCode::SUCCESS)
        }
        [] | ["help" | "--help" | "-h", ..] => {
            print!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        _ => {
            eprint!("{HELP}");
            Ok(ExitCode::from(2))
        }
    };
    // A board under a new name goes by the same rules as the one it came from.
    let boards = || args.iter().skip(1).filter(|a| a.ends_with(".kicad_pcb"));
    let out = args.windows(2).find(|w| w[0] == "-o" && w[1].ends_with(".kicad_pcb")).map(|w| w[1]);
    if let (Ok(_), Some(out), Some(from)) = (&outcome, out, out.and_then(|out| boards().find(|b| **b != out))) {
        if let Err(e) = ecad_finish::bring(from.as_ref(), out.as_ref()) {
            eprintln!("{out}: its rules could not be copied: {e}");
        }
    }
    outcome.unwrap_or_else(|e| {
        eprintln!("error: {}", with_its_file(&e.to_string(), &args));
        ExitCode::FAILURE
    })
}

/// Says once which file it is about, and in plain words that it is not there.
fn with_its_file(words: &str, args: &[&str]) -> String {
    let words = words.replace("No such file or directory (os error 2)", "there is no such file or folder");
    let files = || args.iter().skip(1).filter(|a| !a.starts_with('-') && a.contains(['.', '/', '\\']));
    for file in files() {
        let twice = format!("{file}: {file}: ");
        if words.starts_with(&twice) {
            return words[file.len() + 2..].to_owned();
        }
    }
    if files().any(|f| words.contains(*f)) {
        return words;
    }
    // Only what comes from reading: other words are about something else.
    let missing = words.starts_with("there is no such file");
    let broken = words.starts_with("line ");
    let file = files().find(|f| !missing || !std::path::Path::new(f).exists());
    match file {
        Some(file) if missing || broken => format!("{file}: {words}"),
        _ => words,
    }
}

#[test]
fn faults_name_their_file_once() {
    let gone = "No such file or directory (os error 2)";
    let args = ["merge", "src/lib.rs", "x/gone.kicad_pcb", "--to", "y.kicad_pcb"];
    let expected = "x/gone.kicad_pcb: there is no such file or folder";
    assert_eq!(with_its_file(gone, &args), expected);
    assert_eq!(with_its_file(&format!("x/gone.kicad_pcb: x/gone.kicad_pcb: {gone}"), &args), expected);
    assert_eq!(with_its_file("line 1, column 2: this '(' is never closed", &["drc", "a.kicad_pcb"]), "a.kicad_pcb: line 1, column 2: this '(' is never closed");
    assert_eq!(with_its_file("there is no part R9", &args), "there is no part R9");
}
