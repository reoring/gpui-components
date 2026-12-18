use serde_json::Value;

use crate::{NodePlugin, PluginValue, Socket};

const TEXT: Socket = Socket(1);
const NUMBER: Socket = Socket(2);

impl PluginValue {
    /// The concrete socket for this value: text uses `Socket(1)`, numbers `Socket(2)`.
    pub fn socket(&self) -> Socket {
        match self {
            Self::Text(_) => TEXT,
            Self::Number(_) => NUMBER,
        }
    }

    fn check(&self, expected: Socket, mismatch: &'static str) -> Result<(), &'static str> {
        if self.socket() != expected {
            return Err(mismatch);
        }
        if matches!(self, Self::Number(number) if !number.is_finite()) {
            return Err("Non-finite plug-in number");
        }
        Ok(())
    }
}

impl NodePlugin {
    /// Check a saved configuration after looking up its kind. A different version
    /// requires migration by the host, not reinterpretation by this validator.
    pub fn validate_config(&self, version: u32, config: &Value) -> Result<(), &'static str> {
        if version == 0 || version != self.version {
            return Err("Unsupported plug-in version");
        }
        (self.validate)(config)
    }

    /// Evaluate a current-version configuration. Both sides of the callback must
    /// match the declared sockets, and all numbers must be finite. Validation and
    /// evaluation errors are returned unchanged to the host.
    pub fn run(&self, config: &Value, input: PluginValue) -> Result<PluginValue, &'static str> {
        input.check(self.input, "Wrong plug-in input type")?;
        (self.validate)(config)?;
        let output = (self.evaluate)(config, input)?;
        output.check(self.output, "Wrong plug-in output type")?;
        Ok(output)
    }
}

/// Trusted unary operations and their host-specific widgets, in registration order.
///
/// The registry owns each `W` without requiring a UI framework, `Clone` or `Default`.
/// Only the kind, version and configuration belong in a saved document.
pub struct PluginRegistry<W> {
    entries: Vec<(NodePlugin, W)>,
}

impl<W> Default for PluginRegistry<W> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<W> PluginRegistry<W> {
    /// Bind a widget without replacing any existing registration. Kinds must be
    /// nonblank and unique across versions. Versions start at one, sockets must
    /// represent a [`PluginValue`], and the validator must accept the defaults.
    /// At most one automatic converter can claim each directed pair of unlike types.
    pub fn register(&mut self, plugin: NodePlugin, widget: W) -> Result<(), &'static str> {
        if plugin.kind.trim().is_empty() {
            return Err("Blank plug-in kind");
        }
        if self.get(plugin.kind).is_some() {
            return Err("Duplicate plug-in kind");
        }
        if plugin.version == 0 {
            return Err("Unsupported plug-in version");
        }
        if !matches!(plugin.input, TEXT | NUMBER) || !matches!(plugin.output, TEXT | NUMBER) {
            return Err("Unsupported plug-in socket");
        }
        if plugin.converter {
            if plugin.input == plugin.output {
                return Err("Converter must change socket type");
            }
            if self.converter(plugin.input, plugin.output).is_some() {
                return Err("Ambiguous plug-in converter");
            }
        }
        (plugin.validate)(&(plugin.defaults)())?;
        self.entries.push((plugin, widget));
        Ok(())
    }

    /// Find a declaration and its widget by exact kind.
    pub fn get(&self, kind: &str) -> Option<(&NodePlugin, &W)> {
        self.entries().find(|(plugin, _)| plugin.kind == kind)
    }

    /// Borrow declarations and their widgets in registration order.
    pub fn entries(&self) -> impl Iterator<Item = (&NodePlugin, &W)> {
        self.entries.iter().map(|(plugin, widget)| (plugin, widget))
    }

    /// Find the explicit converter for `from` → `to`. Ordinary operations with
    /// the same sockets never participate in automatic wiring.
    pub fn converter(&self, from: Socket, to: Socket) -> Option<(&NodePlugin, &W)> {
        self.entries()
            .find(|(plugin, _)| plugin.converter && plugin.input == from && plugin.output == to)
    }
}
