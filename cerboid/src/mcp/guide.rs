//! The guides an agent gets for working with a vault through `cerbo mcp`.
//!
//! Four topics, one source file each under `guide/`: `usage` (finding and
//! reading), `management` (changing the vault), `ontology` (types,
//! vocabularies and the RDF graph) and `memory` (what the agent remembers
//! about the vault). Each is rendered for what the session may
//! do: sections between `<!--if write-->`, `<!--if not write-->`,
//! `<!--if host-->` or `<!--if git-->` and `<!--end-->` appear only when the
//! vault lets the agent change it, host access is on, or the vault is
//! git-backed. A tool is written `{{tool:name}}` and comes
//! out as `` `name` ``, so a test can check every tool a guide names exists.
//!
//! The server offers them as the `guide` tool (always, whatever the client
//! supports) and as the resources `cerbo://system/guide/<topic>`. The same texts, with
//! every section, are the skill files `.agents/skills/cerbo-mcp-<topic>/SKILL.md`
//! for agents that run outside the daemon's sandbox.

/// One guide.
pub struct Topic {
    /// The `topic` argument of the guide tool and the end of the resource URI.
    pub id: &'static str,
    pub title: &'static str,
    /// One sentence for resource lists and the tool's help.
    pub about: &'static str,
    source: &'static str,
    /// For the skill file's front matter.
    #[cfg_attr(not(test), allow(dead_code))]
    skill_description: &'static str,
}

pub const TOPICS: [Topic; 4] = [
    Topic {
        id: "usage",
        title: "Using a Cerbo vault",
        about: "Finding and reading: which search to use (by meaning, text, SPARQL, links) and how to read the results.",
        source: include_str!("guide/usage.md"),
        skill_description: "Use when finding or reading notes in a Cerbo vault through the cerbo MCP tools: search by \
meaning, by text or with SPARQL, following links, reading scores. Examples: \\\"Find my notes about Berlin\\\", \
\\\"Which pages link here?\\\"",
    },
    Topic {
        id: "management",
        title: "Managing the vault",
        about: "Changing the vault: safe editing with base_version, creating, moving, renaming, linking, deleting, approvals, files outside the vault.",
        source: include_str!("guide/management.md"),
        skill_description: "Use when changing a Cerbo vault through the cerbo MCP tools: creating, editing, moving, \
renaming, linking and deleting pages safely with base_version, and when changes wait for approval. Examples: \
\\\"Add a page for this meeting\\\", \\\"Move these notes into a folder\\\"",
    },
    Topic {
        id: "ontology",
        title: "Ontologies, vocabularies and the RDF graph",
        about: "Types and prefixes, the known ontologies, what the RDF graph holds, useful SPARQL questions, creating new types.",
        source: include_str!("guide/ontology.md"),
        skill_description: "Use when annotating text with types in a Cerbo vault, choosing among known ontologies \
(schema, foaf, dcterms, skos), querying the RDF graph with SPARQL, or adding a new type to the vault's own vocabulary. \
Examples: \\\"Annotate the people in this page\\\", \\\"There is no type for recipes, add one\\\", \\\"Which \
annotations are broken?\\\"",
    },
    Topic {
        id: "memory",
        title: "Remembering: what you keep about this vault",
        about: "Memories: what is worth remembering about the vault and the person, the four kinds, and how to save, update and delete them.",
        source: include_str!("guide/memory.md"),
        skill_description: "Use when saving, updating or reading what an agent remembers about a Cerbo vault through \
the cerbo MCP memory tools: rules and preferences the person gave, project decisions, pointers outside the vault. \
Examples: \\\"Remember that tech pages go to Hardware\\\", \\\"What do you remember about this vault?\\\"",
    },
];

/// The topic named `id`.
pub fn topic(id: &str) -> Option<&'static Topic> {
    TOPICS.iter().find(|t| t.id == id)
}

/// The topic ids, for messages: `usage, management, ontology, memory`.
pub fn ids() -> String {
    TOPICS.iter().map(|t| t.id).collect::<Vec<_>>().join(", ")
}

/// The URI of a topic as a resource.
pub fn uri(topic: &Topic) -> String {
    format!("cerbo://system/guide/{}", topic.id)
}

/// The topic a resource URI names.
pub fn topic_of_uri(uri: &str) -> Option<&'static Topic> {
    uri.strip_prefix("cerbo://system/guide/").and_then(topic)
}

impl Topic {
    /// This guide for a session that can (or cannot) change the vault, may
    /// (or may not) use host access, in a vault that is (or is not)
    /// git-backed.
    pub fn render(&self, write: bool, host: bool, git: bool) -> String {
        let mut out = String::new();
        let mut skip: Vec<bool> = Vec::new();
        for line in self.source.lines() {
            match line.trim() {
                "<!--if write-->" => skip.push(!write),
                "<!--if not write-->" => skip.push(write),
                "<!--if host-->" => skip.push(!host),
                "<!--if git-->" => skip.push(!git),
                "<!--end-->" => {
                    skip.pop();
                }
                _ if skip.iter().any(|s| *s) => {}
                _ => {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        replace_tools(&out)
    }

    /// Every tool name the source mentions, in order of appearance.
    #[cfg(test)]
    pub fn tools_named(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut rest = self.source;
        while let Some(start) = rest.find("{{tool:") {
            let after = &rest[start + "{{tool:".len()..];
            let end = after.find("}}").expect("an unclosed {{tool:..}} in a guide");
            let name = after[..end].to_string();
            if !names.contains(&name) {
                names.push(name);
            }
            rest = &after[end + 2..];
        }
        names
    }

    /// The skill file for agents outside the sandbox: front matter and every section.
    #[cfg(test)]
    pub fn skill_file(&self) -> String {
        format!(
            "---\nname: cerbo-mcp-{}\ndescription: \"{}\"\n---\n\n{}",
            self.id,
            self.skill_description,
            self.render(true, true, true)
        )
    }
}

/// `{{tool:name}}` to `` `name` ``.
fn replace_tools(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{tool:") {
        out.push_str(&rest[..start]);
        let after = &rest[start + "{{tool:".len()..];
        let end = after.find("}}").expect("an unclosed {{tool:..}} in a guide");
        out.push('`');
        out.push_str(&after[..end]);
        out.push('`');
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// The summary in the server instructions: enough to work, and where the rest is.
pub const SUMMARY: &str = "To find notes: search_hybrid first (by words and by meaning at once, any language), \
search_text with the query in double quotes for an exact string, search_semantic for meaning only, sparql_query for \
structured questions. Annotations look like [Text]{prefix:Type}; check \
ontology_list and ontology_read before choosing a type. Your replies and pages are rendered as markdown (tables, images, links); draw \
diagrams as ```mermaid code blocks. When you learn something worth keeping about the vault or the person, save it with memory_create (or memory_update for one you already have). Four guides explain the rest: call the `guide` tool with \
topic `usage` (finding and reading), `management` (changing the vault), `ontology` (types, vocabularies, the RDF \
graph) or `memory` (what to remember and how); they are also the resources cerbo://system/guide/usage, \
cerbo://system/guide/management, cerbo://system/guide/ontology and cerbo://system/guide/memory.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_only_session_is_told_about_no_tool_that_changes_anything() {
        for topic in &TOPICS {
            for git in [false, true] {
                let text = topic.render(false, false, git);
                for tool in crate::mcp::WRITE_TOOLS.iter().chain(crate::mcp::HOST_TOOLS.iter()) {
                    assert!(!text.contains(tool), "the read-only {} guide names {tool}", topic.id);
                }
            }
        }
        let usage = topic("usage").unwrap().render(false, false, false);
        assert!(usage.contains("`search_semantic`") && usage.contains("`search_text`"));
        // Hybrid search is the default (change `improve-search`, design D7).
        assert!(usage.contains("Start with `search_hybrid`"), "{usage}");
        assert!(SUMMARY.starts_with("To find notes: search_hybrid first"));
        assert!(topic("ontology").unwrap().render(false, false, false).contains("`ontology_read`"));
        // `stale` also counts pages awaiting embedding, which a rebuild does
        // not clear: only `graphStale` calls for one.
        let ontology = topic("ontology").unwrap().render(true, false, false);
        assert!(ontology.contains("says `graphStale` or not usable, run `index_rebuild`"), "{ontology}");
        assert!(!ontology.contains("says stale"), "{ontology}");
        assert!(topic("management").unwrap().render(false, false, false).contains("read-only for you"));
    }

    #[test]
    fn write_and_host_sections_appear_only_when_allowed() {
        let management = topic("management").unwrap();
        assert!(management.render(true, false, false).contains("`page_update`"));
        assert!(!management.render(true, false, false).contains("read-only for you"));
        assert!(!management.render(true, false, false).contains("host_read"));
        assert!(management.render(true, true, false).contains("`host_read`"));
        assert!(management.render(false, true, false).contains("`host_read`"));
        assert!(!management.render(false, true, false).contains("page_update"));
        let ontology = topic("ontology").unwrap();
        assert!(ontology.render(true, false, false).contains("`ontology_add_type`"));
        assert!(ontology.render(false, false, false).contains("you cannot add types or vocabularies"));
        assert!(!ontology.render(true, false, false).contains("you cannot add types or vocabularies"));
    }

    #[test]
    fn git_tools_appear_only_in_a_git_backed_vault_and_write_ones_only_when_allowed() {
        let management = topic("management").unwrap();
        let plain = management.render(true, false, false);
        assert!(!plain.contains("git_"), "{plain}");
        let read = management.render(false, false, true);
        assert!(read.contains("`git_status`") && read.contains("`git_log`"), "{read}");
        for tool in ["git_commit", "git_sync", "git_resolve"] {
            assert!(!read.contains(tool), "the read-only guide names {tool}");
        }
        let write = management.render(true, false, true);
        for tool in ["`git_commit`", "`git_sync`", "`git_resolve`"] {
            assert!(write.contains(tool), "{tool}");
        }
        assert!(write.contains("pushes without asking"), "{write}");
        let usage = topic("usage").unwrap();
        assert!(usage.render(false, false, true).contains("not downloaded"));
        assert!(!usage.render(false, false, false).contains("not downloaded"));
    }

    #[test]
    fn no_marker_is_left_in_the_output() {
        for topic in &TOPICS {
            for (w, h, g) in [(false, false, false), (true, false, true), (false, true, true), (true, true, false)] {
                let text = topic.render(w, h, g);
                assert!(!text.contains("{{") && !text.contains("<!--"), "{} {w} {h}: {text}", topic.id);
            }
        }
    }

    #[test]
    fn every_tool_a_guide_names_is_registered() {
        let registered = crate::mcp::tool_names();
        for topic in &TOPICS {
            for name in topic.tools_named() {
                assert!(registered.contains(&name), "the {} guide names `{name}`, which the server does not offer", topic.id);
            }
        }
    }

    #[test]
    fn the_summary_names_real_tools_and_every_topic() {
        let registered = crate::mcp::tool_names();
        for word in SUMMARY.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if word.contains('_') {
                assert!(registered.iter().any(|t| t == word), "the summary names `{word}`");
            }
        }
        for topic in &TOPICS {
            assert!(SUMMARY.contains(&format!("`{}`", topic.id)), "the summary does not mention {}", topic.id);
            assert!(SUMMARY.contains(&uri(topic)), "the summary does not list {}", uri(topic));
        }
    }

    #[test]
    fn the_guides_describe_the_canvas_tools() {
        // Spec `agent-canvas-tools`, "Canvas tools in the guides".
        let management = topic("management").unwrap().render(true, false, false);
        for word in ["`canvas_create`", "`canvas_edit`", "`addNode`", "`updateNode`", "`removeNode`", "`addEdge`", "`updateEdge`", "`removeEdge`", "`schema:author`"] {
            assert!(management.contains(word), "the management guide lacks {word}");
        }
        let usage = topic("usage").unwrap().render(false, false, false);
        for word in ["`canvas_list`", "`canvas_read`", "`text`", "`file`", "`link`", "`group`", "triple"] {
            assert!(usage.contains(word), "the usage guide lacks {word}");
        }
    }

    #[test]
    fn topics_are_found_by_id_and_by_uri() {
        assert_eq!(topic("ontology").unwrap().title, "Ontologies, vocabularies and the RDF graph");
        assert!(topic("nope").is_none());
        assert_eq!(topic_of_uri("cerbo://system/guide/management").unwrap().id, "management");
        assert!(topic_of_uri("cerbo://system/guide/").is_none() && topic_of_uri("file:///etc/passwd").is_none());
    }

    #[test]
    fn the_skill_files_in_the_repository_are_current() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.agents/skills");
        for topic in &TOPICS {
            let path = root.join(format!("cerbo-mcp-{}/SKILL.md", topic.id));
            let want = topic.skill_file();
            if std::env::var_os("UPDATE_SKILL").is_some() {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &want).unwrap();
            }
            let have = std::fs::read_to_string(&path).unwrap_or_default();
            assert_eq!(have, want, "run `UPDATE_SKILL=1 cargo test -p cerboid mcp::guide` to rewrite {}", path.display());
        }
    }
}
