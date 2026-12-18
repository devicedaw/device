//! Extra outputs of instrument plugins (specs/032-multi-output-plugins).
//!
//! An instrument plugin with more than one output bus plays its main output on its own track;
//! each extra output is heard through an audio track that takes it as its input
//! (`Track::plugin_input`, `Command::SetTrackPluginInput`). This module lists the outputs the
//! engine reports for the "In" popup and the "In" field, and adds one audio track per output
//! ("Create Tracks for Outputs" in the instrument menu, one undo step).

use crate::controller::Controller;
use dstudio_core::{Command, PluginInput, Track, TrackId, TrackKind};

/// An output's display name: what the plugin calls it, else "Out N" counting the main output as
/// Out 1 (so extra output 1 is "Out 2").
pub fn output_name(reported: Option<&str>, output: u16) -> String {
    match reported.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => n.to_string(),
        None => format!("Out {}", output as u32 + 1),
    }
}

/// "In" popup and field text for an output: "<track name> › <output name>".
pub fn input_label(track_name: &str, output: &str) -> String {
    format!("{track_name} › {output}")
}

impl Controller {
    /// The extra output names of `track`'s instrument plugin as the engine reports them (empty
    /// when the track has none, the plugin isn't loaded, or it has one output).
    pub(crate) fn plugin_output_names(&self, track: TrackId) -> Vec<String> {
        let Some(device) =
            self.project().track(track).filter(|t| t.kind == TrackKind::Instrument).and_then(|t| t.instrument_plugin.as_ref())
        else {
            return Vec::new();
        };
        self.engine.plugin_outputs(device.id).iter().enumerate().map(|(i, n)| output_name(Some(n), i as u16 + 1)).collect()
    }

    /// Every extra output `reader` could play, in track order: (label, input).
    pub(crate) fn plugin_input_choices(&self, reader: TrackId) -> Vec<(String, PluginInput)> {
        let mut v = Vec::new();
        for t in self.project().tracks.iter().filter(|t| t.id != reader && t.kind == TrackKind::Instrument) {
            for (i, name) in self.plugin_output_names(t.id).iter().enumerate() {
                v.push((input_label(&t.name, name), PluginInput { track: t.id, output: i as u16 + 1 }));
            }
        }
        v
    }

    /// The "In" field text of a track playing `input` (the name it waits for when the plugin
    /// is missing or has fewer outputs).
    pub(crate) fn plugin_input_label(&self, input: PluginInput) -> String {
        let track = self.project().track(input.track).map(|t| t.name.clone()).unwrap_or_default();
        let names = self.plugin_output_names(input.track);
        input_label(&track, &output_name(names.get(input.output as usize - 1).map(String::as_str), input.output))
    }

    /// "In" popup: play `input` on `track` (None = stop), one undo step. A device input the
    /// track had is dropped in the same step.
    pub(crate) fn set_track_plugin_input(&mut self, track: TrackId, input: Option<PluginInput>) {
        let Some(t) = self.project().track(track).filter(|t| t.kind == TrackKind::Audio) else { return };
        if t.plugin_input == input && (input.is_none() || t.input.is_none()) {
            return;
        }
        let mut commands = Vec::new();
        if input.is_some() && t.input.is_some() {
            commands.push(Command::SetTrackInput { track, input: None });
        }
        commands.push(Command::SetTrackPluginInput { track, input });
        self.execute(Command::Batch { label: "Input Change".into(), commands });
    }

    /// The extra outputs of `source`'s plugin that no track plays yet.
    pub(crate) fn unrouted_outputs(&self, source: TrackId) -> Vec<(u16, String)> {
        let taken: Vec<u16> =
            self.project().tracks.iter().filter_map(|t| t.plugin_input.filter(|i| i.track == source).map(|i| i.output)).collect();
        self.plugin_output_names(source)
            .into_iter()
            .enumerate()
            .map(|(i, n)| (i as u16 + 1, n))
            .filter(|(o, _)| !taken.contains(o))
            .collect()
    }

    /// "Create Tracks for Outputs": one audio track per extra output of `source`'s plugin that
    /// no track plays yet, right after the instrument track and the tracks already playing its
    /// outputs, named after the output, in the instrument track's colour and group. One undo
    /// step. Returns how many tracks were added.
    pub(crate) fn create_output_tracks(&mut self, source: TrackId) -> usize {
        let outputs = self.unrouted_outputs(source);
        let p = self.project();
        let Some(at) = p.track_index(source) else { return 0 };
        if outputs.is_empty() {
            return 0;
        }
        let (color, group) = (p.tracks[at].color, p.tracks[at].output);
        // After the instrument and every track already reading it that directly follows it.
        let mut index = at + 1;
        while p.tracks.get(index).is_some_and(|t| t.plugin_input.is_some_and(|i| i.track == source)) {
            index += 1;
        }
        let commands: Vec<Command> = outputs
            .into_iter()
            .enumerate()
            .map(|(k, (output, name))| {
                let mut t = Track::new(TrackId(0), TrackKind::Audio, &name, color);
                t.plugin_input = Some(PluginInput { track: source, output });
                t.output = group;
                Command::AddTrack { index: Some(index + k), track: t }
            })
            .collect();
        let n = commands.len();
        if self.execute(Command::Batch { label: "Create Tracks for Outputs".into(), commands }) { n } else { 0 }
    }
}

/// The engine's multi-output test CLAP (outputs "Main", "Kick", "Snare"), for the self-test and
/// review screenshots. Only loads where the engine's test plugins were built.
pub(crate) fn test_plugin() -> dstudio_core::PluginRef {
    dstudio_core::PluginRef {
        format: dstudio_core::PluginFormat::Clap,
        id: "studio.dstudio.test.multiout".into(),
        path: Some(dstudio_engine::test_plugin_dir().join("DStudioTestMultiOut.clap").to_string_lossy().into_owned()),
        name: "DStudio Test MultiOut".into(),
        vendor: "DStudio".into(),
        version: "1.0.0".into(),
        kind: dstudio_core::PluginKind::Instrument,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_are_named_by_the_plugin_else_numbered_after_the_main_output() {
        assert_eq!(output_name(Some("Kick"), 1), "Kick");
        assert_eq!(output_name(Some("  "), 1), "Out 2");
        assert_eq!(output_name(None, 3), "Out 4");
        assert_eq!(input_label("Drums", "Snare"), "Drums › Snare");
    }
}
