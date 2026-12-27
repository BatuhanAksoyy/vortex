//! What of Vortex's session features a harness has.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Features {
    /// The skills, hooks and MCP servers the chat lists and changes.
    pub extensions: bool,
    /// A prompt cache that expires, which the chat counts down.
    pub prompt_cache: bool,
    /// Ultracode: the highest effort short of max, with work spread over
    /// subagents.
    pub ultracode: bool,
    pub steering: Steering,
    pub refusals: Refusals,
}

/// What becomes of a message for the turn that runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steering {
    /// The agent takes it at its next step, also one to hand to a subagent
    /// in the background.
    Taken,
    /// The agent refuses it; it waits for the turn to end.
    Waits,
}

/// How an agent hears what the user says as they turn a request down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusals {
    /// With the refusal itself.
    Heard,
    /// It hears only the refusal; the turn goes on and takes the words as a
    /// message.
    Steered,
    /// It hears only the refusal, which ends its turn; the words start the
    /// next one.
    EndTurn,
}

impl Features {
    pub const ALL: Self = Self {
        extensions: true,
        prompt_cache: true,
        ultracode: true,
        steering: Steering::Taken,
        refusals: Refusals::Heard,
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
