//! What of Vortex's session features a harness has.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Features {
    /// Skills and hooks the chat lists and changes.
    pub skills_and_hooks: bool,
    /// A prompt cache that expires, which the chat counts down.
    pub prompt_cache: bool,
    /// Ultracode: the highest effort short of max, with work spread over
    /// subagents.
    pub ultracode: bool,
}

impl Features {
    pub const ALL: Self = Self {
        skills_and_hooks: true,
        prompt_cache: true,
        ultracode: true,
    };
}

/// What the user turned on for a session beyond its model and effort. A
/// process takes them when it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Boosts {
    /// Faster replies from the same model, billed apart from the plan.
    pub fast: bool,
    pub ultracode: bool,
}
