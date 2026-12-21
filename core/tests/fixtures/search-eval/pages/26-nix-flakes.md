+++
uuid = "5ea7c4e0-0000-4000-8000-000000000026"
title = "Заметки по Nix flakes"
+++
- `nix develop` открывает devShell проекта, `direnv` делает это сам при входе в каталог.
- `inputs.<name>.follows` заставляет зависимость использовать тот же nixpkgs.
- `nix flake update` обновляет flake.lock; потом обязательно `nix build`.
- Новые файлы нужно добавить в git, иначе flake их не увидит.
