# Навыки агента и установка для хостов

English version: [agent skills and host installation](../agent-install.md).

TakeQuill хранит единственный канонический набор навыков в `skills/`. Установщик
копирует целые папки навыков в каталог обнаружения выбранного хоста на уровне
проекта. Он не меняет пользовательскую конфигурацию и не устанавливает
исполняемый файл TakeQuill.

Из каталога проекта запустите скрипт из клона TakeQuill:

```powershell
python D:\path\to\takequill\scripts\package_agent_skills.py --host codex --project-dir .
```

Поддерживаемые значения `--host` и пути:

| Хост | Путь навыков проекта |
| --- | --- |
| Codex | `.agents/skills/` |
| Claude Code | `.claude/skills/` |
| Pi | `.agents/skills/` |
| Oh My Pi | `.omp/skills/` |
| OpenCode | `.opencode/skills/` |
| Antigravity CLI (`agy`) | `.agents/skills/` |

Установщик можно запускать повторно. Совпадающие существующие файлы остаются
без изменений. Если установленный файл навыка отличается от канонического,
установка останавливается до копирования и выводит все конфликты. Перед их
устранением проверьте и сохраните локальные изменения: установщик их не
перезаписывает. Посторонние файлы в папке навыка сохраняются.

## Маркетплейс плагинов Codex

В репозитории есть `.agents/plugins/marketplace.json`, который публикует манифест
плагина `.codex-plugin/plugin.json` из корня репозитория для обнаружения
маркетплейса Codex. Для публичного клона добавьте маркетплейс GitHub и установите
плагин через Codex CLI:

```text
codex plugin marketplace add lukavtz/takequill
codex plugin add takequill@takequill
```

Регистрация маркетплейса и установка плагина Codex изменяют активный профиль
Codex. Упомянутый выше упаковщик работает только в проекте и не влияет на
профиль.

## Проверка

Проверьте копирование и обработку конфликтов, не затрагивая настоящий проект:

```powershell
python -m unittest discover -s tests -p test_agent_skill_packaging.py -v
```

Чтобы проверить обнаружение хостом, создайте новый пустой временный проект,
установите навыки с выбранным `--host` и запустите хост из каталога проекта.
Успешная команда CLI для версии или справки подтверждает только наличие
исполняемого файла. Считайте обнаружение проверенным лишь после того, как агент
распознает и использует навык TakeQuill. Запишите версию хоста, путь установки и
результат в `docs/host-support.md`.

## Официальная документация хостов

- [Навыки и упаковка плагинов Codex](https://developers.openai.com/codex/plugins/build)
- [Навыки Claude Code](https://code.claude.com/docs/en/skills)
- [Навыки Pi](https://docs.pi.dev/latest/skills)
- [Навыки Oh My Pi](https://github.com/can1357/oh-my-pi/blob/main/docs/skills.md)
- [Навыки OpenCode](https://opencode.ai/docs/skills/)
- [Навыки агента Antigravity](https://antigravity.google/docs/skills/)
