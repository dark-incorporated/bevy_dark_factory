//! **The bevy_blueprint MCP server**, as a library.
//!
//! The binary is the server; this is the half the tests read. **The tool declarations live here**
//! so that a test can check the reference against them without parsing source text — a test that
//! parses source text is a test of the source text, and it passes when the text is right and the
//! server is wrong.
//!
//! # What it is
//!
//! An MCP server for the [bevy_blueprint](https://github.com/dark-incorporated/bevy_dark_factory) world editor. It
//! speaks the Model Context Protocol over **stdio** and reaches the running editor over the Bevy
//! Remote Protocol, so an agent can drive the editor through typed operations instead of
//! synthesising keystrokes.

pub mod brp;
pub mod decide;
pub mod docs;
pub mod sequence;

/// **The tools a server serves for one kind of agent** (`dark_factory_mcp --surface`, `docs/design/hot-chrome.md` C7; HC-06, #773).
///
/// - **`project`**, the default, is the agent that works on a game: every tool named `editor_*` is merged into the hidden list
///   (`Blueprint::with_hidden`), so it is absent from the agent's tool list and refused if called.
/// - **`editor_dev`** is the editor development agent, started by the editor's terminal in the editor's own checkout: it serves every
///   tool.
///
/// The `editor_*` tools are the ones aimed at the editor's own interface, and the editor answers them only in development mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Surface {
    /// An agent working on a project: no `editor_*` tool.
    #[default]
    Project,
    /// The editor development agent: every tool.
    EditorDev,
}

/// **The prefix of every tool aimed at the editor's own interface.** A tool that starts with it is served on the `editor_dev`
/// surface only.
pub const EDITOR_TOOL_PREFIX: &str = "editor_";

impl Surface {
    /// The word `--surface` takes for [`Surface::Project`].
    pub const PROJECT_WORD: &'static str = "project";
    /// The word `--surface` takes for [`Surface::EditorDev`].
    pub const EDITOR_DEV_WORD: &'static str = "editor_dev";

    /// **The surface a `--surface` word names**, or the sentence that names the two there are.
    pub fn parse(word: &str) -> Result<Surface, String> {
        match word {
            Self::PROJECT_WORD => Ok(Surface::Project),
            Self::EDITOR_DEV_WORD => Ok(Surface::EditorDev),
            other => Err(format!(
                "`{other}` is not a surface this server has: the surfaces are `{}` and `{}`.",
                Self::PROJECT_WORD,
                Self::EDITOR_DEV_WORD
            )),
        }
    }

    /// **The tools this surface does not serve**, out of every tool the build has: on `project`, each one named `editor_*`.
    pub fn hidden(self, tools: &[String]) -> Vec<String> {
        match self {
            Surface::Project => tools.iter().filter(|name| name.starts_with(EDITOR_TOOL_PREFIX)).cloned().collect(),
            Surface::EditorDev => Vec::new(),
        }
    }
}

/// **How fast `blueprint_decide` answers, in the words the tool's description uses** (#456, #457).
///
/// **The one place the latency is written**: the server's tool description (`main.rs`) and the reference's
/// copy of it (`docs.rs`) both build their sentence from this. A macro, not a `const`, because an attribute's
/// description is assembled with `concat!`, which takes literals. Then regenerate `docs/mcp-tools.md`
/// (`cargo run -q -p dark_factory_mcp -- --emit-docs > docs/mcp-tools.md`).
///
/// **What the figure covers, and what it does not.** `latency_ms` times `Transport::send` and nothing else
/// (`decide::Measured`): the decision model's round trips. It does **not** include the editor taking the
/// still, so it is not what an agent waits. Measured 2026-11-21 on big against the local `d3-flash`, five calls
/// per cell with a **different `state` every call** (llama-server caches prompts, so a repeated body measures
/// the cache):
///
/// | the model, one call | text only | with a 27 kB still |
/// |---|---|---|
/// | 1 question | 36 ms | 76 ms |
/// | 3 questions | 107 ms | 203 ms |
/// | 4 questions | 150 ms | 261 ms |
/// | 8 questions | 320 ms | 597 ms |
///
/// The repo's own three-question fixture (`crates/bevy_oracle/fixtures/request.json` with its 164 kB image)
/// re-measured at **613 ms** beside a running benchmark arm, against the 397 ms
/// `docs/decide/serving-d3-flash.md` recorded on an idle card: the difference is contention, and it is why the
/// sentence below is rounded rather than a promise.
///
/// **What an agent waits is longer and is unmeasured.** The editor's capture is the part nobody has timed, so
/// the description says the model's number and names the rest as unmeasured instead of blaming a component.
///
/// **A cold call is seconds**: 5.34 s for the first request after llama-swap has unloaded the model. That is
/// `ttl`, not the tool; the benchmark's keep-alive exists for it.
#[macro_export]
macro_rules! decide_latency {
    () => {
        "in a fraction of a second for the model itself (about 150 ms for four questions without a picture, 260 ms with one; what you wait also includes the still being taken, which is not counted here)"
    };
}

/// **The version, for the server's own handshake.**
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// **A stable number for a picture's contents** — FNV-1a, 64-bit, as lowercase hex.
///
/// Sixteen hex digits, so it reads as one token in an answer and two answers differ at a glance when
/// the pixels moved. Chosen over a cryptographic hash because the question is equality, not
/// tampering, and over a hand-rolled checksum because FNV-1a is a published construction with no
/// tuning to get wrong (Fowler, Noll & Vo, *FNV*, 1991). No dependency is taken for it.
///
/// **Here and not in the binary**, so the test that pins its properties calls *this* function
/// rather than a restatement of it. A test of a copy passes when the copy is right and the server is
/// wrong — the failure mode this crate's `lib.rs` exists to avoid (see its module note).
///
/// Published vectors, which `the_fingerprint_matches_the_published_vectors` checks: `""` is
/// `cbf29ce484222325`, `"a"` is `af63dc4c8601ec8c`, `"foobar"` is `85944171f73967e8`, and
/// `"hello"` is `a430d84680aabd0b`.
pub fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}
