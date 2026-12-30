# Git Sync

← [Concepts](cerbo:///341a2c9f-a428-4546-8abf-5b0788092ba9)

**[Git sync]{schema:DefinedTerm}** keeps the full history of a [Vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42) and syncs it between machines, with the vault as its own [Git]{schema:SoftwareApplication} repository.

> **In plain words:** Git is a time machine for files. Each [commit]{schema:DefinedTerm} is a saved snapshot you can go back to, which makes it a safety net for everything you and your agents change.

## Key facts

- Set up with `cerbo git init --remote <url>`, over HTTPS or SSH. Name the repository `<name>.cerbo.git`, like the vault folder. Status and conflicts are shown **per page**, not per file.
- The **Vault history** button in the toolbar shows the uncommitted changes, each with **View diff** and **Discard changes**, and every commit of the vault.
- The **History** tab shows a page's commits: **Preview** a change as a word diff, or **Restore** the page as it was.
- [Cerbo]{schema:SoftwareApplication} writes the commit subject and trailers, so the history says which pages changed and how.
- An [Agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) gets `git_status`, `git_log`, `git_show`, `git_commit`, `git_sync` and `git_resolve`. Its commits are marked `Cerbo-Trigger: agent`.
- ⚠️ In `auto` mode an agent's sync **pushes without asking**.
- Agents never see your Git credentials and can't rewrite history.

## In the tutorial

- [9. Git Sync](cerbo:///d8ba3fdd-cfe7-4afe-928a-3a3e0e2c1bdd)
- [3. AI Agents and MCP](cerbo:///1b051d69-606b-42d6-b02b-fc3e117f8156)