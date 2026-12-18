# 9. Git Sync

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad)

A vault can be its own Git repository. Git keeps the full history of every page and syncs the vault between machines. It is also your safety net for agent work: every change an agent made can be looked up and rolled back.

> **In plain words:** Git is a time machine for files. Each "commit" is a saved snapshot you can return to.

## Commands

```bash
cerbo git init                                         # repository on main, first commit
cerbo git init --remote https://forge.example/u/notes.git
cerbo git status                 # changes listed per page: edited, renamed, deleted
cerbo git commit -m "Packed for the trip."
cerbo git log --object <uuid>    # history of one page
cerbo git logout forge.example   # forget the stored token for a host
```

You can also ask the agent: "Commit today's changes with a short summary." Its commits are marked `Cerbo-Trigger: agent` and credit the agent by name.

## What Cerbo does for you

- It writes the commit subject and trailers that list which pages changed and how.
- It reports conflicts **per page** (text, title, properties, deletion), so you resolve them one page at a time.
- It keeps HTTPS tokens in the system credential store. Headless runs use `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN`. Agents never see them.
- It never touches a Git repository *around* the vault, such as a code project.

> ⚠️ With the agent level at `auto`, the agent's `git_sync` **pushes without asking**. Use `approve` if pushes should wait for you.
