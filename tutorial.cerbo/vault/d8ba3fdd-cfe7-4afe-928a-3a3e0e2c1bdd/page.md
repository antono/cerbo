# 9. Git Sync

← [Cerbo Tutorial](cerbo:///0e360eba-5a4d-4b72-9367-054ba81520ad) · 📖 Concepts: [Git Sync](cerbo:///1bcef174-7fda-4ab1-a414-fd0c5f6c9674), [Permission Level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f)

A [vault](cerbo:///0eee6ec5-6f8b-4075-a07a-2a2562e26d42) can be its own [Git]{schema:SoftwareApplication} repository. [Git](cerbo:///1bcef174-7fda-4ab1-a414-fd0c5f6c9674) keeps the full history of every page and syncs the vault between machines. It is also your safety net for [agent](cerbo:///1ed35740-a914-42a4-86c4-ad3beb1f242b) work: every change an agent made can be looked up and rolled back.

> **In plain words:** Git is a time machine for files. Each "[commit]{schema:DefinedTerm}" is a saved snapshot you can return to.

## Commands

```bash
cerbo git init                                         # repository on main, first commit
cerbo git init --remote https://forge.example/u/notes.cerbo.git
cerbo git init --remote git@forge.example:u/notes.cerbo.git    # over SSH
cerbo vault clone https://forge.example/u/notes.cerbo.git      # → notes.cerbo in the vault storage
cerbo git status                 # changes listed per page: edited, renamed, deleted
cerbo git commit -m "Packed for the trip."
cerbo git log --object <uuid>    # history of one page
cerbo git logout forge.example   # forget the stored token for a host
```

Name the repository after the vault folder, `<name>.cerbo.git`, so every clone lands in a proper vault folder. A repository with another name is still cloned into `<name>.cerbo`, with a warning that advises renaming it.

You can also ask the agent: "Commit today's changes with a short summary." Its commits are marked `Cerbo-Trigger: agent` and credit the agent by name.

## In the desktop app

- The git indicator in the toolbar shows the number of changes and the commits to push (↑) or pull (↓). A click opens one **Commit & sync** dialog: write a message, commit and sync in one go.
- The **Vault history** button shows the whole vault: uncommitted changes on top, each with **View diff** and **Discard changes** (back to the last commit), and the commits below.
- **Add vault from git** clones a vault and shows its progress.
- The **History** tab lists the commits of the open page. **Preview** shows a commit's change as a word diff, and **Restore** brings back the page (text, title and folder, or all files of a database) as that commit left it, as a new commit on top.
- Remote URL fields have an **HTTPS / SSH** switch.

## What Cerbo does for you

- [Cerbo]{schema:SoftwareApplication} writes the commit subject and trailers that list which pages changed and how.
- It reports conflicts **per page** (text, title, properties, deletion), so you resolve them one page at a time.
- It keeps HTTPS tokens in the system credential store. Headless runs use `CERBO_GIT_USERNAME` and `CERBO_GIT_TOKEN`. Agents never see them.
- Over SSH it takes keys from `ssh-agent` or `~/.ssh`, asks for a key's passphrase only when needed and keeps it in memory, and checks the host against `known_hosts`: an unknown host is shown with its fingerprint, a changed one is refused.
- It never touches a Git repository *around* the vault, such as a code project.

> ⚠️ With the agent's [permission level](cerbo:///8f55780c-4c6b-4f15-bb2c-bf147e2ffb3f) at `auto`, its `git_sync` **pushes without asking**. Use `approve` if pushes should wait for your [approval](cerbo:///243eb146-4264-4521-9ddd-b2bc2f9972e8).