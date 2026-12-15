# Служебная заметка миграции команд для 2.11.3 (не официальный документ)

Это рабочий помощник агента для задачи 2.11.3; не часть модели и не публикуемая документация. После завершения миграции заметку нужно удалить. Канон модели — [commands-model.ru.md](commands-model.ru.md).

| Текущая команда/форма         | Решение по модели                         | Действие в 2.11.3                                                                                                           |
| :---------------------------- | :---------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------- |
| `open <path> [key=value ...]` | Остаётся; data/session + placement в focused view (replace); первый view создаётся и фокусируется | Сохранить синтаксис; проверить атомарность и фокус; при появлении нескольких view — правило `view=`/нового view по §7 модели |
| `save [path]`                 | Упразднена до полноценных сессий (4.13)   | Удалить из каталога, диспетчера, CLI/UI/help и тестов; убрать из `docs/commands.md`; подсказка о будущих сессиях по желанию |
| `load-session <path>`         | Упразднена до 4.13                        | Удалить из каталога, диспетчера, CLI/UI/help и тестов; убрать из `docs/commands.md`                                         |
| `profile-save`, `profile-list`, `profile-delete`   | Глобальные, остаются | Проверить, что view-селекторы не принимаются и отвергаются                                                                  |
| `range <min> <max> [axis=]`   | Targeted; manual range; без `mode=`       | Запретить `mode=` (подсказка: `mode=auto` → `fit`, `mode=manual` → `pin`); поддержать `view=`; атомарность                  |
| `zoom`, `pan`                 | Targeted; остаются                        | Поддержать `view=`; сохранить per-axis manual semantics и атомарность                                                       |
| `fit [axes=]`                 | Targeted; единственный возврат в auto + refit; без `mode=` | Поддержать `view=`; проверить валидацию `axes=` и OHLC `left`                                              |
| `range-mode axis=<id> mode=<auto\|manual>`         | **Удалена**          | Удалить из каталога/кода/документации/тестов; `mode=manual` → `pin`, `mode=auto` → `fit`; подсказка в ошибке                |
| `pin [axis=<id>]`             | **Новая**                                 | Добавить в каталог и обработчик: текущий видимый диапазон оси становится manual без смены границ; default `axis=x`; `left` на OHLC отвергать; `view=` поддержать |
| `vline`, `hline`, `zone`      | Targeted annotations; остаются            | Поддержать `view=`; валидация до изменений; на неактивный view — без смены фокуса                                           |
| `clear-annotations`           | Targeted annotations; остаётся            | Очищает аннотации целевого view (по умолчанию focused); `view=` без переноса фокуса                                         |
| `chart ...`                   | Targeted view style + series; остаётся    | Поддержать `view=`; `series=`/`dataset=` по §4; сохранить multi-target `axes=`/`series=` по §3; `pane=` не принимать без pane-операций; отвергать неподдерживаемые селекторы |
| `table [key=value ...]`       | Глобальная UI-панель/состояние таблицы    | Не принимать `view=`/target-селекторы; отвергать с объяснением                                                              |
| `status`                      | Глобальная интроспекция                   | Добавить/сохранить отображение координат фокуса (`view=<id>`, optional `pane=`) в согласованном формате; view-селекторы не принимать, если не решено иначе |
| `range-mode`, `save`, `load-session` в docs/тестах | Удалены              | Убрать все упоминания из `docs/commands.md`, README/подсказок и тестов командной поверхности                                |
| `readonly` статус-строки/командная строка | Координаты фокуса в status bar и справа в command bar | Добавить компактные `key=value` координаты; Level-2 не дублирует                                    |
| `help [command]`, `quit`      | Глобальные control                        | Без view-селекторов; `help`/Level-2 из единого `CommandSpec`                                                                |
| `CommandSpec`                 | Расширяемая метаданная (positionals/options/selectors/target class/availability/MCP) | Расширить структуру и использовать в help/completion/availability; без второго каталога |

Проверки для 2.11.3: `CARGO_INCREMENTAL=0 cargo check --workspace`, `CARGO_INCREMENTAL=0 cargo test --workspace`, `CARGO_INCREMENTAL=0 cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`.
