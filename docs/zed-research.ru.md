# Zed — исследование иерархии виджетов, фокуса, вкладок и pickers (RU)

Статус: технический справочный отчёт к задачам 2.10 (модель фокуса), 2.14 (picker) и Stage 4 (UI-панели/вкладки). Не нормативная спецификация vvv; смысловые решения и правила для vvv — в [focus-model.ru.md](focus-model.ru.md). Документ сохраняет детали исследования, чтобы не повторять кодо-копание.

## Источник исследования

- Локальный снимок исходников Zed: `tmp/zed-main/` (git-коммит: `f685a8b`  (`main`); версия workspace в `tmp/zed-main/Cargo.toml:1028` — `0.62`).
- Основные пути: `crates/workspace/src/{workspace,pane_group,pane,item,dock,status_bar,toolbar,modal_layer,focus_follows_mouse,history_manager}.rs`, `crates/workspace/src/persistence/{model,persistence}.rs`, `crates/gpui/src/{window,key_dispatch,app}.rs`, `crates/ui/src/components/{tab_bar,tab}.rs`, `crates/picker/src/picker.rs`, `crates/command_palette/src/`, `crates/file_finder/src/file_finder.rs`, `crates/tab_switcher/src/tab_switcher.rs`, `crates/editor/src/{editor,items}.rs`, `crates/project_panel/src/project_panel.rs`, `crates/breadcrumbs/src/breadcrumbs.rs`, `crates/go_to_line/src/cursor_position.rs`, `assets/keymaps/`.
- Ссылки ниже даны относительно `tmp/zed-main/` (`crates/...`).

## 1. Краткое резюме

- Иерархия Zed: **Window/MultiWorkspace → Workspace → PaneGroup (дерево сплитов) → Pane (плоский список вкладок-Item) → Item**. Дополнительно есть **Dock**-панели (left/bottom/right) со своими списками panel-ов и собственным фокусом.
- В Zed два разных уровня фокуса: **keyboard focus** (GPUI `Window.focus` / `FocusHandle`, рендер-дерево) и **structural active** (`Workspace.active_pane`, `Pane.active_item_index`). Это полезное разделение, хотя реализация привязана к GPUI.
- Команды адресуют преимущественно focus path/индексы (`ActivateItem(usize)`, `ActivatePane(usize)`), а не селекторы по id/имени. Стабильных tab id нет; persisted `ItemId` нестабильны.
- Закрытие активной вкладки использует MRU (`activation_history`) и настройку `activate_on_close`; последняя панель не удаляется. Глобальной истории фокуса нет.
- Один буфер (`Buffer`/`MultiBuffer`) может отображаться в нескольких `Editor`/panes; содержимое общее, view-состояние независимое (при split копируется).
- Pickers — единый модальный `Picker<D>` с `PickerDelegate`: поиск, список, preview, multi-select, `confirm(secondary)`, меню действий. Модалки сохраняют/восстанавливают `previous_focus_handle`; picker не должен скрыто менять постоянный фокус.
- Status bar — набор независимых `StatusItemView` активного item (путь, язык, `line:col`, диагностика и т.п.); breadcrumb живёт в `Toolbar`.

## 2. Иерархия виджетов и контейнеров

- **MultiWorkspace** — корень окна: `active_workspace_id`, optional sidebar, `sidebar_open`, `previous_focus_handle` — `crates/workspace/src/multi_workspace.rs:330-348,473-489,558-592`.
- **Workspace** (`workspace.rs:1653-1734`): `center: PaneGroup`, `left_dock`/`bottom_dock`/`right_dock`, `panes: Vec<Entity<Pane>>`, `active_pane: Entity<Pane>`, `last_active_center_pane`, `status_bar`, `modal_layer`, `toast_layer`, `titlebar_item`/`window_tabs_item`, `sidebar_focus_handle`. Toolbar принадлежит каждому Pane, не Workspace. Раскладка окна: titlebar → (left dock, center, right dock) + bottom dock → status bar (`workspace.rs:10171-10243,10324-10382`).
- **PaneGroup** — дерево сплитов: `Member::Axis(PaneAxis { axis, members, flexes, bounding_boxes }) | Member::Pane(Entity<Pane>)` — `pane_group.rs:29-32,263-267,602-608`. `split/remove/move_to_border/swap/resize`; при удалении панели ось схлопывается, если остался один member — `pane_group.rs:156-166,692-732`. Групп вкладок внутри панели нет: вкладки — плоский `Vec` item-ов в `Pane`.
- **Pane** (`pane.rs:399-455`): `items: Vec<Box<dyn ItemHandle>>`, `active_item_index`, `preview_item_id`, `pinned_tab_count`, `focus_handle`, `activation_history`, `last_focus_handle_by_item`, `nav_history`, `toolbar`. `Item`/`ItemHandle` — абстракция вкладки: `tab_content`/`tab_content_text`, `item_focus_handle`, `serialize`, `project_path`, `buffer_kind`, `clone_on_split` — `item.rs:170-187,478-529`; `item_id()` = GPUI `EntityId` — `item.rs:1044-1046`.
- **Dock** (`dock.rs:273-319`): фиксированные позиции `Left/Bottom/Right`; внутри `panel_entries: Vec<PanelEntry>`, `active_panel_index: Option<usize>`, `is_open`, `zoom`. `Panel` trait: `persistent_name()`, `panel_key()`, `position()`, `activation_focus_handle()`, `set_active()`, опционально `pane() -> Option<Entity<Pane>>` — `dock.rs:36-101`; активная панель дока — `active_panel_index` — `dock.rs:922-957`.
- **TabBar/Tab** — горизонтальная полоса вкладок + прокрутка + start/end children — `crates/ui/src/components/tab_bar.rs:92-152`; визуальное состояние активной/неактивной вкладки — `crates/ui/src/components/tab.rs:109-179`.

## 3. Фокус: keyboard focus и structural focus

### 3.1 GPUI keyboard focus

- `Window.focus` хранит `Option<FocusId>` — `crates/gpui/src/window.rs:2977-3007`. `FocusHandle` — ключ в `FocusMap`; `FocusId::contains_focused` проверяет вхождение в отрендеренное `dispatch_tree` — `window.rs:499-560,627-640`. `Focusable` — трейт с `focus_handle(&self, cx)` — `window.rs:728-736`.
- Клавиатурный фокус один на окно и не обязан совпадать со структурной активной панелью.
- При потере фокуса используется `focus_lost_restore_target` (ближайший живой focusable-предок) — `crates/gpui/src/window.rs:2983-2992`; Workspace применяет его на `on_focus_lost` — `workspace.rs:1960-1965`.

### 3.2 Structural active в Workspace/Pane

- `Workspace.active_pane: Entity<Pane>` и отдельно `last_active_center_pane` — `workspace.rs:1666-1667`; `Workspace::active_pane()` — `workspace.rs:6634-6636`.
- `Workspace::focused_pane(window, cx)` возвращает pane активной панели дока, если фокус внутри дока, иначе `active_pane` — `workspace.rs:6638-6649`.
- `Pane.active_item_index` + `active_item()` — `pane.rs:410,1380-1386`. `Pane.has_focus(window, cx)` = focus handle самой панели или `item_focus_handle` активного item (учёт отложенной передачи фокуса) — `pane.rs:658-669`.
- `impl Focusable for Pane` возвращает `self.focus_handle` — `pane.rs:4410-4414`; `Workspace::focus_handle()` возвращает handle активной панели — `workspace.rs:10098-10102`.
- `Pane::new` подписывается на `on_focus/on_focus_in/on_focus_out` — `pane.rs:553-566`. В `focus_in`: отметка `was_focused`, `update_history`, эмит `Event::Focus`; если focused именно pane handle — восстановление `last_focus_handle_by_item[active_item]` или фокус на `item_focus_handle`; иначе запоминается `last_focus_handle_by_item[active_item]` — `pane.rs:671-717`.
- Workspace слушает события center Pane — `workspace.rs:1986-1987,5120-5121`:
  - `pane::Event::Focus` → `handle_pane_focused`: обновляет status bar, `active_pane`, `last_active_center_pane` — `workspace.rs:6269-6338,6457-6460`;
  - `pane::Event::ActivateItem { local, focus_changed }`: если `local` и панель не active — `set_active_pane`; если active — обновляет active path/followers — `workspace.rs:6399-6417`.
- **Dock focus:** у Dock свой focus handle — `dock.rs:275-286,308-312`; root `track_focus` — `dock.rs:1326-1330`. При `on_focus` фокус переводится на `active_panel.activation_focus_handle()` — `dock.rs:423-434`; `Panel::activation_focus_handle` — куда ставить фокус при активации — `dock.rs:36-46`. `handle_panel_focused` не меняет `active_pane` — `workspace.rs:2894-2902,6340-6343`.
- **Dock ↔ center:** `focused_dock_position` проверяет `dock.focus_handle.contains_focused` — `workspace.rs:2626-2639`; закрытие дока при фокусе внутри переводит фокус в `active_pane.focus_handle`, открытие — в `active_panel.activation_focus_handle` — `workspace.rs:4735-4789`; `focus_or_unfocus_panel` — `workspace.rs:4958-5002`; `focus_center_pane` фокусирует `item_focus_handle` активного item — `workspace.rs:4924-4930`; `fallback_focus_handle` — zoomed dock panel или `active_pane.focus_handle` — `workspace.rs:5046-5062`.
- **Focus follows mouse:** опция `focus_follows_mouse { enabled, debounce }`, по умолчанию disabled, debounce 250 ms — `workspace_settings.rs:64-68,155-167`; hover планирует дебаунс-фокус, не перебивает более глубокий дочерний handle и `retains_focus` (меню/попап) — `focus_follows_mouse.rs:19-75`; подключено к Pane и Dock — `pane.rs:4655`, `dock.rs:1330`.

### 3.3 Модалки и восстановление фокуса

- `ModalLayer` запоминает `previous_focus_handle` перед открытием; фокусирует модал через `defer_in`; при закрытии восстанавливает прежний handle только если фокус всё ещё внутри модала — `modal_layer.rs:143-193,224-262`.
- Клик по затемнённой области закрывает модал; клик внутри не всплывает — `modal_layer.rs:285-316`.
- Общего focus restore stack нет: одиночный `previous_focus_handle` у модала, `previous_focus_handle` в MultiWorkspace, `last_focus_handle_by_item` в Pane, локальные сохранения в right_click_menu/popover_menu — `multi_workspace.rs:481,575-592`, `pane.rs:412,686-708`, `right_click_menu.rs:258-266`, `popover_menu.rs:282-293`.
- GPUI даёт только `focus_lost_restore_target`; глобальной истории фокуса нет.

## 4. Команды и адресация цели

- Действия dispatch-ятся по focused element: `Window::dispatch_action` берёт focus node из отрендеренного дерева (или root) и идёт по пути root↔focus; capture listeners, затем bubble, остановка первым обработчиком — `crates/gpui/src/window.rs:3145-3158,7424-7530`; `crates/gpui/src/app.rs:3018-3031`, `key_dispatch.rs:563-572`.
- Keybindings выбираются по `KeyContext` вдоль focus path: Pane добавляет `"Pane"`/`"EmptyPane"`/toolbar-контекст; Workspace — `"Workspace"` и контексты открытых доков — `pane.rs:4416-4427`, `workspace.rs:8412-8459`.
- Действия Pane (`SplitLeft/Right/...`, `ActivateItem`, `ActivatePrevious/NextItem`, `CloseActiveItem`, `TogglePinTab`, `GoBack/GoForward`, `ToggleZoom`) регистрируются на корне Pane — `pane.rs:4439-4599`; действия Workspace (`Save`, `ActivateNext/PreviousPane`, `ActivatePaneLeft/...`, `ToggleLeftDock`, `CloseItemInAllPanes`, `ActivatePane(usize)`) — на корне Workspace — `workspace.rs:8462-8858`.
- Поэтому Pane-действие срабатывает для панели, в чьём поддереве фокус; Workspace-действие обычно адресует `active_pane`/`active_item`.
- `item_for_action` предпочитает item с `item_focus_handle.contains_focused`, иначе `active_item` — `workspace.rs:4507-4512`. `activate_pane_in_direction` определяет origin по focus в sidebar/доках/центре — `workspace.rs:5955-5991`; resize/toggle/panel-действия ищут dock с фокусом — `workspace.rs:3793-3815,4735-4789,4887-4922,10052-10070`.
- **Адресация только индексами**, не id/именем:
  - `pane::ActivateItem(usize)` — индекс вкладки в текущей панели — `pane.rs:105-108,4488-4498`;
  - `workspace::ActivatePane(usize)` — индекс в `center.panes()`; за границей — clone-split вправо — `workspace.rs:504-507,5866-5879`;
  - `MoveItemToPane { destination: usize, focus, clone }` — `workspace.rs:509-537,5881-5930`;
  - `close_item_by_id(EntityId)`/`remove_item` — внутренние API Pane, не действия — `pane.rs:1657-1667,2085-2121`;
  - `CloseItemInAllPanes` — по `single_file_project_path` — `workspace.rs:4606-4665`.
- `Pane::activate_item(index, activate_pane, focus_item)` меняет `active_item_index`, деактивирует прежний item, пишет history/toolbar/status bar, при `focus_item` фокусирует `item_focus_handle`, эмитит `Event::ActivateItem { local: activate_pane, focus_changed: focus_item }` — `pane.rs:1470-1511,2554-2559`; Workspace по `ActivateItem` синхронизирует `active_pane` — `workspace.rs:6399-6417`.
- Открытие: `open_path_preview` по умолчанию использует `last_active_center_pane` — `workspace.rs:5263-5281`; `open_project_item` — `active_pane` — `workspace.rs:5652-5690`; `Pane::open_item` дедуплицирует singleton-item в панели и активирует существующий, иначе создаёт новый — `pane.rs:1054-1128`.
- Глобальные действия на App/Workspace доступны из любого фокуса; item-действия живут в поддереве item и останавливают bubble при обработке.

## 5. Переходы фокуса, закрытие, fallback, история

- **Клик по вкладке:** single click → `activate_item(ix, true, true)`; double click → снятие preview и возможный Rename; middle click закрывает не-pinned; кнопка close → `close_item_by_id` — `pane.rs:2935-2966,3017-3049`.
- **Split/close/reorder:** `SplitLeft/Right/Up/Down` и `SplitAndMove*` в Pane; `SplitMode::{ClonePane, EmptyPane, MovePane}` — `pane.rs:214-247,4445-4474`; `MovePane` при одной панели становится EmptyPane + перенос focus — `pane.rs:2561-2585`. Workspace: `split_and_move` переносит `active_item` в новую панель; `split_and_clone` клонирует item (`clone_on_split`) и форкает nav history — `workspace.rs:6514-6564`; `add_pane` сразу фокусирует новую панель — `workspace.rs:5105-5128`. Drag вкладки: `handle_tab_drop` переносит между панелями; с модификатором — clone; бросок на край панели — split — `pane.rs:3868-3965`.
- **Закрытие активного item:** без удаления pinned (иначе активируется первый non-pinned tab в панели, затем ищется панель с non-pinned tab) — `pane.rs:1596-1655`. `_remove_item` выбирает преемника по `ItemSettings.activate_on_close`: `History` — последний из `activation_history` (MRU) с fallback на левого соседа; `Neighbour` — правый, иначе левый; `LeftNeighbour` — левый — `pane.rs:2124-2166`. Если панель опустела и `close_pane_if_empty`, эмитится `Event::Remove { focus_on_pane }`; при `when_closing_with_no_tabs` отправляется `CloseWindow` — `pane.rs:1602-1609,2168-2193`. При массовом закрытии активный item закрывается последним — `pane.rs:1964-1974`.
- **Закрытие панели/последней панели:** Workspace `remove_pane` → `center.remove(&pane)`. Если корень PaneGroup — единственный `Member::Pane`, `remove` возвращает `Ok(false)` — последняя панель не удаляется — `pane_group.rs:156-166`, `workspace.rs:6595-6624`. Иначе `force_remove_pane`: при `focus_on` фокусирует его; для удалённой активной панели берёт `self.panes.last()` (не пространственного соседа), активирует/фокусирует, если нет модалки — `workspace.rs:7953-7977`.
- **Preview и pinned:** максимум один `preview_item_id` на панель; новый preview закрывает старый и встаёт на его индекс; редактирование может снять preview; при переключении на другой item старый preview снимается — `pane.rs:977-1052,1134-1140,1188-1210`, `workspace.rs:5692-5710,5720-5727`. Pinned — ведущие вкладки `0..pinned_tab_count`; закрытие активной pinned без `close_pinned` активирует non-pinned (в панели, затем в другой) — `pane.rs:2781-2787,1613-1645`.
- **История:** глобальной focus history/jumplist нет. Есть per-pane `activation_history` (MRU для закрытия и LRU-лимита вкладок) — `pane.rs:813-824,1513-1524,1858-1893`; per-pane `nav_history` (backward/forward/closed stacks, tag stack) — `pane.rs:462-483,872-911`, форкается при clone-split — `workspace.rs:6550-6553`; `HistoryManager` — недавние workspace для OS jump list — `history_manager.rs:20-24,80-109`; `Workspace.last_active_center_pane` — одна последняя центральная панель.
- **Persistence фокуса:** сохраняются структурные флаги: `SerializedPane { active, children, pinned_count }`, где `active = pane.has_focus(window, cx)` (не `Workspace.active_pane`!), `SerializedItem { kind, item_id, active, preview }` — `workspace.rs:11202-11240`, `persistence/model.rs:390-404,486-500`. Сохраняется дерево PaneGroup (`Axis`/flexes/children) и `DockData { visible, active_panel: persistent_name, zoom }` — `persistence/model.rs:121-145,197-202,229-236`, `workspace.rs:2558-2599`. При восстановлении active pane берётся из `SerializedPane.active`, иначе первая; затем `set_active_pane` и `focus_self` — `workspace.rs:8211-8287,10098-10102`. Внутренний focus handle item, `activation_history`, `nav_history` не сериализуются.

## 6. Несколько представлений одного буфера и открытие

- `Editor` хранит `buffer: Entity<MultiBuffer>` (`crates/editor/src/editor.rs:977`); проектный `Buffer` — общая сущность; `Editor::for_buffer` оборачивает его в `MultiBuffer::singleton` — `editor.rs:1875-1883`; `ProjectItem::for_project_item` получает `Entity<Buffer>` — `crates/editor/src/items.rs:1561-1607`.
- `Editor::clone_on_split` → `Editor::clone`: новый Editor с тем же `self.buffer.clone()`, но копией display_map/folds/selections/scroll/searchable/read_only — `editor.rs:1894-1925`, `items.rs:877-891`. Буфер общий, view-состояние копируется при создании и далее независимо; обычное открытие файла в другой панели создаёт отдельный Editor над тем же буфером.
- **Dedup в панели:** `Pane::open_item`/`add_item_inner` ищут существующий item по `item_id` или для `Singleton` по `ProjectEntryId`/`project_path` и активируют его — `pane.rs:1066-1087,1263-1333`.
- **Между панелями:** `open_path_preview(..., pane=None, ...)` при `reveal_if_open` ищет панель с уже открытым item и переиспользует её; явный `pane` отключает `reveal_if_open` — `workspace.rs:5249-5357`. `split_path_preview` создаёт новую панель и открывает item там — `workspace.rs:5476-5525`. `CloseItemInAllPanes` матчит по `single_file_project_path` — `workspace.rs:4606-4665`.
- **FileFinder (quick open):** confirm открывает в текущей/последней активной центральной панели через `open_path_preview`; secondary confirm (Ctrl-Enter/Alt-Enter) вызывает `split_path_preview` (split вправо) — `crates/file_finder/src/file_finder.rs:1914-1973,2328-2335`, `crates/picker/src/picker.rs:1026-1064`. Есть также Split Left/Right/Up/Down (Ctrl+H/J/K/L в контексте FileFinder). Preview при открытии управляется настройкой `enable_preview_from_file_finder`; batch открытие принудительно `allow_preview=false`. Фокус item берётся только при dismiss, `activate=true` всё равно отражает открытие вкладки — `file_finder.rs:1924-1929,1952-1955`.

## 7. Идентификаторы, имена, вкладки

- Runtime id item — GPUI `EntityId` (`item.rs:528,1044-1046`); PaneId как отдельного типа нет, используется `Entity<Pane>`/EntityId; PanelHandle в доке имеет `panel_id()` — `dock.rs:103-105,154-156`. WorkspaceId (`i64`) — id в БД; `ItemId = u64` — для сериализации — `persistence/model.rs:481-491`.
- Persisted item id **нестабилен**: `items.item_id` в БД не уникален, PK `(item_id, workspace_id)` — `persistence.rs:603-615`; в `load_workspace` прямо сказано «Our ItemIds aren't stable» — `workspace.rs:8375-8377`. Стабильного пользовательского tab id для адресации нет.
- **Отображаемые имена:** заголовок даёт item (`tab_content_text`), tooltip — `tab_tooltip_text` (для Editor — абсолютный путь/title) — `item.rs:173-187`, `editor/src/items.rs:707-740,2305-2354`. Дубли разводятся через `detail`: `tab_details` вызывает `compute_disambiguation_details`, повышая detail для коллизий; редактор добавляет родительские сегменты пути — `pane.rs:5067-5071`, `crates/util/src/disambiguate.rs:14-58`, `editor/src/items.rs:2315-2354`. Отдельного уникального tab title/id уровня Workspace нет; Rename — опциональное действие item — `pane.rs:2938-2951`.
- **Persistence:** дерево/порядок вкладок, `kind/item_id/active/preview`, `pinned_count`, `active` панели, `active_panel` доков по persistent_name, zoom; item-состояние отдельно по `(item_id, workspace_id)` — `persistence/model.rs:197-236,390-404,486-500`, `editor/src/items.rs:1254-1283,1463-1531`.
- **Tab Switcher:** picker (`ctrl-tab`) с режимами CurrentPane / AllPanes / OpenInActivePane; поиск по названию в AllPanes, дедупликация по пути; других команд адресации неактивной вкладки по имени/id нет — `crates/tab_switcher/src/tab_switcher.rs:50-99,274-300,430-570,679-855,782-798`.

## 8. Pickers и command palette

- Все модальные pickers реализуют `PickerDelegate` и `Picker<D>` (`crates/picker/src/picker.rs:127-164,164-439`): `name()` (ключ персистентности), `match_count`, `selected_index`, `update_matches -> Task`, `confirm(secondary, ...)`, `dismissed`, `can_select`, `select_on_hover`, `render_match`, `render_editor`, `render_footer`, `actions_menu`, `try_get_preview_data_for_match`, опционально `supports_multi_select` + `confirm_multi`.
- Picker — модальный `ModalView` (`picker.rs:2118`), размещается через `workspace.toggle_modal`; клавиатура: `SelectNext/Previous`, `Confirm`, `SecondaryConfirm`, `Cancel`, `ToggleMultiSelect`, `MultiSelectNext`, `TogglePreview`, `ToggleActionsMenu`, `ConfirmInput` — `picker.rs:59-95,900-1165`. Список — `uniform_list`/`list`, hover может менять selection при `select_on_hover` — `picker.rs:1135-1165,1425-1480`. Preview-панель поддерживает layout Right/Below/Hidden, read-only редактор; персистятся shape/layout — `picker.rs:69-129,1303-1308,1597-1637`, `crates/picker_preview/src/picker_preview.rs:72-105,132-158`, `crates/picker/src/persistence.rs:11-102`.
- **FileFinder:** история + поиск по проекту + создание файла; query `:line`/`:start-end`; `supports_multi_select=true`; `confirm(secondary=true)` открывает split; `OpenWithoutDismiss`; меню Split Left/Right/Up/Down; `confirm_multi` открывает выбранные, split-вариант кладёт все в один новый split — `crates/file_finder/src/file_finder.rs:56-63,131-158,278-347,1956-1974,2012-2044,2056-2109,2206-2399,2443-2461`; `assets/keymaps/specific-overrides.json:26-34`.
- **CommandPalette:** `Command { name, action, usage }` из `window.available_actions(cx)` с фильтрацией; аргументы действий не вводятся, confirm делает `window.dispatch_action`; secondary — `ChangeKeybinding`; история/usage в SQLite — `crates/command_palette/src/command_palette.rs:116-143,196-227,714-725,755-758`, `persistence.rs:43-130`.
- **TabSwitcher:** временно активирует вкладку для preview и возвращает исходные активные при dismiss/cancel; `confirm` активирует выбранную; `OpenInActivePane` переносит/клонирует item в текущую панель — `crates/tab_switcher/src/tab_switcher.rs:274-300,430-570,679-855`.
- **RecentProjects/OpenPathPrompt:** режимы CurrentWindow/NewWindow, secondary-модификатор меняет смысл; `OpenPathPromptResult { paths, open_in_new_window }` — `crates/recent_projects/src/recent_projects.rs:534-590,1037-1115,1688-1830`; `crates/open_path_prompt/src/open_path_prompt.rs:171-200,878-906`.
- **Прочие pickers:** TextFinder, BranchList, Outline, ProjectSymbols, CallHierarchy, WorktreePicker, RepositorySelector, StashPicker, LanguageSelector, EncodingSelector, ThemeSelector, ToolchainSelector, LspCommandSelector и др. (все через `PickerDelegate`). `GoToLine` — не Picker, а отдельный модал — `crates/go_to_line/src/go_to_line.rs:28-48,57-110`.
- Picker/модал не должен незаметно менять постоянный фокус: FileFinder активирует item визуально, но фокус передаёт только при закрытии; TabSwitcher запоминает и восстанавливает активные вкладки; `ModalLayer` восстанавливает previous focus только если фокус всё ещё в модале — `file_finder.rs:1952-1955`, `tab_switcher.rs:815-855`, `modal_layer.rs:224-253`.

## 9. Визуальная индикация и status bar

- **Активная pane:** `PaneAxisElement::paint` рисует `border_selected` на активном leaf и может затемнять неактивные (`inactive_opacity`), но только если `pane == active_pane && pane.has_focus(window, cx)`; по умолчанию `ActivePanelModifiers`: `border_size=0.0`, `inactive_opacity=1.0` — `crates/workspace/src/pane_group.rs:960-965,1403-1453`, `workspace_settings.rs:70-87`.
- **Вкладки:** выбранная вкладка использует `tab_active_background`/`text` и другую border-геометрию — `crates/ui/src/components/tab.rs:109-180`; `Pane::render_tab` передаёт `selected`, `preview`, `deemphasized: !self.has_focus(...)`; при deemphasized активная вкладка становится `Muted`, неактивная `Hidden` — `pane.rs:2851-2877`, `item.rs:141-155`. Dirty/conflict — dot Accent/Warning; диагностика на иконке — `pane.rs:5073-5083,2803-2848`. Preview-вкладка — italic — `editor/src/items.rs:835`. Pinned отображаются первыми/отдельно — `pane.rs:2715-2790,3535-3582`.
- **Доки:** активная кнопка панели дока получает `toggle_state(is_active_button)`, тултип меняется на «Close … Dock»; при открытом доке рисуется border — `dock.rs:1416-1428,1525-1544,1326-1345`.
- **Status bar:** `StatusBar` хранит `active_pane`, при `set_active_pane` переподписывается и вызывает `StatusItemView::set_active_pane_item(active_item)` — `status_bar.rs:42-59,338-406`; вызов при `handle_pane_focused` — `workspace.rs:6279-6281`.
  - `ActiveFileName` — project-relative путь, полный путь в tooltip — `crates/workspace/src/active_file_name.rs:26-70`;
  - `ActiveBufferLanguage` — язык активного Editor — `crates/language_selector/src/active_buffer_language.rs:29-85`;
  - `CursorPosition` — `line:col` и счётчики выделения, debounce 50 ms — `crates/go_to_line/src/cursor_position.rs:210-263,268-297`;
  - `DiagnosticIndicator`/`DiagnosticSummary` — `crates/diagnostics/src/items.rs:155-183,247-270`; encoding/line-ending/edit prediction/vim mode и др.
  - Общий набор элементов слева/справа — `crates/zed/src/zed.rs:632-648`.
- **Toolbar/Breadcrumbs:** `Toolbar` с локациями `Hidden | PrimaryLeft | PrimaryRight | Secondary`, `set_active_item`/`focus_changed` — `crates/workspace/src/toolbar.rs:56-68,203-229`; `Breadcrumbs` как `ToolbarItemView`, хранит `pane_focused` — `crates/breadcrumbs/src/breadcrumbs.rs:83-126`. В workspace/dock отдельного глобального breadcrumb нет.
- **Окно:** titlebar формируется шаблоном `window_title_format` из активного item/проекта — `workspace.rs:6969-7046`.

## 10. Сопоставление терминов Zed ↔ vvv

| Zed                                             | Ближайшее в vvv                                                | Важное различие                                                                                        |
| :--------------------------------------------   | :------------------------------------------------------------- | :----------------------------------------------------------------------------------------------------- |
| `Workspace` (окно + проект + center/docks)      | `Session panel` (UI panel с tab groups) + часть `Session`      | Zed Workspace — окно редактора, не сохранённый исследовательский контекст; `Session` в vvv — сохраняемое состояние (датасеты, views, аннотации, тема). |
| `PaneGroup` (дерево сплитов Pane)               | `split layout` / совокупность `tab group` внутри session panel | В Zed дерево состоит из Pane; в vvv split layout раскладывает tab groups, а не отдельные View.         |
| `Pane` (полоса вкладок + active Item + focus)   | `Tab group` (полоса вкладок + активная вкладка)                | **Не** наш `chart pane`: chart pane — внутренняя полоса OHLC view (Chart engine). В Zed `Pane` — контейнер вкладок. |
| `Item` / `ItemHandle` (вкладка: редактор, терминал, панель) | `Tab` → ровно один `View` (OHLC/generic/table)     | В vvv один tab = один view; Zed Item несёт свою реализацию.                                            |
| `Dock` + `Panel` (left/bottom/right)            | `UI panel` / `session panel` (частично)                        | Доки Zed — переключаемые панели-инструменты; в vvv session panel — основной контейнер визуализации.    |
| `active_pane` / `active_item` vs `Window.focus` | `focus path` vs `keyboard focus`                               | Наше разделение соответствует этому различению, но хранится в core/session state, а не в GPUI-хэндлах. |
| `item_id`/`EntityId`, persisted `ItemId`        | стабильный числовой `View id` в сессии                         | Zed не имеет стабильного пользовательского id; vvv вводит простой номер для адресации `view=`.         |
| `PickerDelegate`/`Picker`                       | будущий `Picker` (2.14)                                        | Берём идею единого модального компонента, но действия идут через единый core/command слой.             |

## 11. Что из этого следует для vvv

Подробные решения — в [focus-model.ru.md](focus-model.ru.md); здесь кратко, что именно подтвердило исследование:

- **Взять:** разделение structural focus / keyboard focus; remembered active child контейнера; MRU/neighbour fallback при закрытии; явный target при открытии; preview/pinned как будущий UX-слой (не в 0.1.0); disambiguation имён вкладок; status bar как реестр индикаторов активного контекста; modal/picker restore policy.
- **Не копировать:** GPUI `FocusHandle`/render-tree focus; `focus_follows_mouse`; отсутствие стабильных tab id; вычисление active из `has_focus` при сериализации; дуализм dock/center; сложную систему доков и preview/pinned-правил; отсутствие глобальной focus history (в vvv она тоже отложена, но это решение, а не наследование ограничения).
- **Использовать при реализации:** 2.11 (синтаксис `view=`/`panel=`/`group=` и правила выбора цели), 2.14 (picker с действиями replace/new view/tab/group, без скрытой мутации фокуса), 4.15 (UI вкладок/групп), 3.19/UI (визуальная индикация active/focus).

## 12. Пробелы и открытые вопросы по Zed

- Нет стабильного tab id и командной адресации неактивной вкладки по имени/id (только индексы и Tab Switcher); для vvv это осознанное отличие.
- Нет глобальной focus history/back-forward; есть только per-pane MRU и nav history.
- Persisted active панели зависит от `has_focus` в момент сохранения (фокус в доке/модалке может дать неожиданный restore) — в vvv избегаем.
- `focus_follows_mouse` выключен по умолчанию и является отдельной опцией; в vvv hover не меняет фокус.
- Preview/pinned и закрытие имеют много ветвей; при переносе идей в vvv нужен явный упрощённый контракт.
- Большинство pickers дублируют логику «открыть/создать» внутри делегатов; в vvv открытие должно жить в одном operation-слое.
