//! Device application core.
//!
//! * [`model`]: the authoritative project data model (application thread only)
//! * [`command`]: validated, invertible, serialisable edit commands
//! * [`controllers`]: mod wheel, pitch bend and pedal points inside MIDI clips
//! * [`history`]: undo/redo document wrapper
//! * [`persist`]: versioned project files with external media references
//! * [`snapshot`]: derivation of immutable engine session descriptions
//! * [`clip_automation`]: automation that goes along with a moved, copied or deleted clip
//! * [`chord`]: chord symbols along the song (the chord track)
//! * [`tempo`]: the tempo map (tempo changes during a song) and every time conversion
//! * [`transcribe`]: the notes a recording plays (audio to MIDI)
//! * [`warp`]: audio clip warping (tempo following, speed, markers, transients)

pub mod assistant;
pub mod automation;
pub mod builtin;
pub mod chains;
pub mod chord;
pub mod clip_automation;
pub mod command;
pub mod comp;
pub mod controllers;
pub mod device;
pub mod effect_edit;
pub mod history;
pub mod import;
pub mod instrument;
pub mod key_change;
pub mod keymap;
pub mod library;
pub mod listen;
pub mod midi;
pub mod midi_record;
pub mod midi_takes;
pub mod model;
pub mod modulation;
pub mod overlap;
pub mod persist;
pub mod range;
pub mod render_plan;
pub mod scale;
pub mod section_follow;
pub mod shape;
pub mod silence;
pub mod smart_quantize;
pub mod smf;
pub mod snapshot;
pub mod steer;
pub mod steps;
pub mod tempo;
pub mod transcribe;
pub mod warp;

pub use automation::{AutoPoint, AutomationLane, AutomationTarget, SynthParam};
pub use chord::{Chord, ChordEvent};
pub use command::{Command, EditError};
pub use comp::{ClipTakes, CompPart, CopyKey};
pub use controllers::{Controller, ControllerLane, ControllerPoint};
pub use device::{Device, DeviceId, DeviceSample, ModLink, ModParam, PluginFormat, PluginKind, PluginRef, Slice};
pub use history::{Document, Origin};
pub use instrument::SynthParams;
pub use midi::{MidiClip, Note};
pub use midi_takes::{MidiTakeState, MidiTakes};
pub use model::*;
pub use steps::{StepCell, StepLane, StepPattern, StepRate, StepRows};
pub use tempo::{TempoMap, TempoPoint};
pub use warp::{ClipWarp, Transient, WarpMarker, WarpMode};
