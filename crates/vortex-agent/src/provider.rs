/// One way to sign in to a harness that keeps its own accounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    /// What the harness calls the service, e.g. `openai`.
    pub id: String,
    pub name: String,
    /// Which of the service's sign-in methods this is.
    pub method: String,
}
