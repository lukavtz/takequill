# Настройка среды разработки

[English](../development.md)

В CI используется Rust 1.87.0. Установите локально Rust 1.87.0 с компонентами
`rustfmt` и `clippy`, затем выполните:

```sh
rustup toolchain install 1.87.0 --profile minimal --component clippy --component rustfmt
cargo +1.87.0 fmt --all -- --check
cargo +1.87.0 clippy --locked --all-targets -- -D warnings
cargo +1.87.0 build --locked
cargo +1.87.0 test --locked
python -m unittest discover -s tests -p test_skill_distribution.py -v
python -m unittest discover -s tests -p test_agent_skill_packaging.py -v
python scripts/check-media-toolchain.py
```

CLI всё ещё разрабатывается. Для запланированных команд inspect и render
используются внешние исполняемые файлы `ffmpeg` и `ffprobe`; в этот репозиторий
они не входят. При необходимости установите их из официальных источников.
В CI FFmpeg устанавливается из пакетов Ubuntu, Homebrew или полной сборки
Chocolatey для Windows. В Linux runner также устанавливаются заголовочные
файлы PipeWire для разработки. Скрипт `scripts/check-media-toolchain.py`
проверяет наличие обеих программ и кодировщиков `libvpx-vp9` и `libopus`.
Минимальные версии будут указаны, когда контракт CLI будет реализован.

Навыки для конкретных хостов разрабатываются в одном экземпляре в каталоге
`skills/`. Изменения контракта CLI нужно одновременно отражать в исходных
навыках и таблице поддержки хостов.
