//! The state for Prometheus, in its text format:
//! <https://prometheus.io/docs/instrumenting/exposition_formats/>

use crate::app::Last;
use crate::checks::decimal;
use crate::release::VERSION;
use crate::{App, Board};

impl<B: Board> App<B> {
    pub(crate) fn metrics(&self) -> String {
        let state = self.board.state();
        let signal = state.network.as_ref().map(|network| network.signal.into());
        let mut text = String::new();
        let mut gauge = |name: &str, help: &str, lines: &[(String, f64)]| {
            if !lines.is_empty() {
                text += &format!("# HELP meter_{name} {help}\n# TYPE meter_{name} gauge\n");
            }
            for (label, value) in lines {
                text += &format!("meter_{name}{label} {value}\n");
            }
        };
        let each = |number: fn(&Last) -> Option<f64>| -> Vec<_> {
            let line = |last: &Last| Some((format!("{{id=\"{}\"}}", last.id), number(last)?));
            self.last.iter().filter_map(line).collect()
        };
        let one = |value: Option<f64>| -> Vec<_> {
            value.map(|value| (String::new(), value)).into_iter().collect()
        };
        gauge("value", "Value of the meter, in its unit", &each(|last| decimal(last.value.as_deref()?)));
        gauge("rate_per_minute", "Change of the value per minute", &each(|last| Some(last.rate_per_minute)));
        let problem = |last: &Last| Some(f64::from(u8::from(!last.is_valid())));
        gauge("problem", "1 if the last reading was not accepted", &each(problem));
        let time = self.last.first().and_then(|last| last.time).map(|time| time as f64);
        gauge("last_reading_seconds", "Time of the last reading", &one(time));
        gauge("interval_minutes", "Time between two readings", &one(Some(self.config.interval.into())));
        gauge("uptime_seconds", "Time since the device started", &one(Some(state.uptime as f64)));
        gauge("free_memory_bytes", "Free internal memory", &one(Some(state.free_memory as f64)));
        let temperature = state.temperature.map(f64::from);
        gauge("temperature_celsius", "Temperature of the chip", &one(temperature));
        gauge("wifi_signal_dbm", "Strength of the Wi-Fi signal", &one(signal));
        let (id, board, version) = (&state.id, state.board, VERSION);
        text += "# HELP meter_info The device\n# TYPE meter_info gauge\n";
        text + &format!("meter_info{{id=\"{id}\",board=\"{board}\",version=\"{version}\"}} 1\n")
    }
}
