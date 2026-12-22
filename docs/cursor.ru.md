# Курсор и перекрестие vvv

Статус: **реализовано** (2026-12-22; финальная модель настроек); документ — единственный источник истины по семантике курсора. Синтаксис, ключи, значения по умолчанию и примеры команды `cursor` живут в [commands.md](commands.md) §3.5; термины и mapping команд — в [terminology.md](terminology.md) / [terminology.ru.md](terminology.ru.md). Этот файл не дублирует их.

## 1. Два независимых слоя курсора

- **Системная иконка мыши** — `CursorIcon` вендора (`Default`, `Crosshair`, `Grab`, `Grabbing`, `EwResize`, `NsResize`, `Pointer`, `Move`), возвращается движком в `InputResult.cursor` и применяется UI (`apply_cursor`) по региону и жесту.
- **Нарисованное перекрестие** — overlay-слой движка (`Chart`/`Plot`): пунктирные линии, подписи координат и (на `Plot`) hover-highlight.

Слои независимы: `lines=`, `labels=` и `magnet=` управляют нарисованным перекрестием и привязкой, `icon=` — иконкой мыши над полем графика. Иконки осей (`EwResize`/`NsResize`), панорамирования (`Grabbing`/`Grab`) и объектов (`Pointer`/`Move`) сохраняются; активный drawing-жест `Chart` и armed/creating drawing сохраняют `Crosshair`. На `Plot` найденный hover-элемент даёт `Pointer` и приоритетнее `Crosshair`. По умолчанию `icon=cross`: над полем графика показывается `Crosshair`, даже если `lines=off`; `icon=arrow` возвращает `Default` над полем.

## 2. Настройки (без режимов)

`mode=`, `CursorMode` и пресеты `off|follow|magnet` удалены. Настройки ортогональны и хранятся per view:

| Настройка        | Значения                                 | По умолчанию | Смысл |
| :--------------- | :--------------------------------------- | :----------- | :---- |
| `lines=`         | `off`, `cross`, `horizontal`, `vertical` | `off`        | Форма нарисованных пунктирных линий. |
| `labels=`        | `<bool>`                                 | `false`      | Подписи координат на осях; работают и при `lines=off`. |
| `highlight=`     | `<bool>`                                 | `true`       | Hover-highlight элемента на `Plot`; ключ отвергается на `Chart`. |
| `icon=`          | `cross`, `arrow`                         | `cross`      | Иконка мыши над полем графика: `cross` — `Crosshair`, `arrow` — `Default`. |
| `magnet=`        | `<bool>`                                 | `false`      | Привязка перекрестия к ближайшему видимому нарисованному элементу/слою. |
| `magnet-radius=` | конечное число CSS px `> 0`              | `12`         | Радиус привязки magnet (и общий радиус hover-близости на `Plot`). |

Нарисованный слой активен, когда `lines != off` или `labels=true`; иначе движок получает `CrosshairMode::Hidden`, и `magnet=true` без линий и подписей хранится, но не действует (это не ошибка). `highlight` независим от линий, подписей и magnet и может показываться при выключенном перекрестии. Ключ `dot` не вводится: vendor `dot` остаётся по умолчанию выключенным, а подсветка данных принадлежит `highlight`.

Старые пресеты выражаются комбинациями (иконка `cross` и `highlight=true` по умолчанию независимы во всех):
- `off`    → `lines=off   labels=false magnet=false`;
- `follow` → `lines=cross labels=true  magnet=false`;
- `magnet` → `lines=cross labels=true  magnet=true`.

Пресеты в GUI — более позднее удобство поверх этих настроек, не отдельная модель.

## 3. Поведение по движкам

- **Chart (OHLC).** `lines` отображается в `CrosshairStyle { vertical, horizontal, labels, dot }`, `labels` — в `labels`; при `lines=off` и `labels=false` режим `Hidden`, иначе `Magnet` при `magnet=true`, иначе `Normal`. `dot` остаётся выключенным; `highlight` не применяется.
  - X всегда привязан к центру бара под указателем (дискретная временная шкала). В `Normal` Y следует за указателем; в `Magnet` Y привязывается к ближайшему из O/H/L/C этого бара для первой видимой не-volume price-серии в pane, только если он в пределах `magnet-radius` CSS px (и внутри полосы графика); иначе Y остаётся у указателя.
  - Вертикальная линия проходит по всем pane, горизонтальная и подпись цены — по pane под указателем. Подписи цены/времени рисуются только при `labels=true` и включённой оси (`appearance.price_axis`/`time_axis`); скрытая ось подавляет свою подпись. Подпись цены выровнена по подписям оси (`pane.plot.right() + pad`), без смещения в follow/magnet.
  - Press по полю возвращает hover-иконку (без вспышки `Crosshair` при `icon=arrow`), затем drag даёт `Grabbing`.
- **Plot (generic).** Активность та же (`lines != off` или `labels=true`); режим `Normal` без magnet, `Magnet` с magnet, иначе `Hidden`.
  - `Normal`: якорь — сырой указатель внутри поля графика.
  - `Magnet`: якорь — ближайший видимый нарисованный элемент/слой в пределах `magnet-radius` CSS px; при попадании в стековый слой выбирается слой под указателем. Если в радиусе цели нет, overlay следует за указателем (не исчезает).
  - `labels`: X-подпись под полем при видимой оси X; для даты/времени — полный формат `YYYY-MM-DD [HH:MM]` как на Chart (`format_crosshair_time` с учётом смещения оси), для категорий — имя категории, для чисел — формат оси. Y-подписи рисуются одновременно для обеих видимых осей значений (левой и правой), скрытая ось свою подпись подавляет. Цвета — `theme.crosshair_label_bg/text`; при `labels=false` линии остаются, при `lines=off` подписи работают.
  - `highlight` (`hover_highlight`) — независимая подсветка найденного hover-элемента; использует hover hit-testing и может показываться при выключенных линиях/подписях.
  - `dot` не вводится; значение `style.dot` по умолчанию выключено.

## 4. Нарисованная геометрия, радиус и hover

Hit-testing, hover-highlight и magnet на `Plot` следуют **нарисованной** позиции, а не сырым значениям серий:

- стековые бары/области отдают слой running sum, на который попал указатель, и владеющую серию (`Hit.mark`);
- `Hit.y` — верхняя нарисованная граница слоя (running-sum end для стека; значение серии для обычного бара/области), а не середина прямоугольника и не сырое значение;
- `base` задаёт нижнюю границу/полосу слоя; верхняя граница значения остаётся значением серии; будущий `y_scale` применяется к обеим границам;
- `Hit.pos` — нарисованный якорь: точка для line/scatter, верхняя грань для баров/областей, центр для ячейки/waterfall.

Радиус общий для magnet и hover-близости на `Plot` (`magnet-radius` + touch-допуск 8 CSS px для касания):

- magnet срабатывает только для видимого нарисованного элемента/слоя в пределах радиуса (`snap_shape`); линия/область/scatter проверяются евклидовой близостью к точке, бары/ячейки/waterfall — расстоянием до прямоугольника; сортированные поиски ограничены видимым диапазоном;
- hover-highlight точек (line/area/scatter) использует евклидову близость вокруг точки для сортированных и несортированных данных (никакого неограниченного highlighting по X), с тем же радиусом плюс размер символа/вершины/касания; бары/ячейки/waterfall остаются прямоугольными;
- на `Chart` X остаётся центром бара, а magnet Y ограничен радиусом и полосой графика; drawing-якорь (`anchor_at`) использует тот же радиус.

## 5. Команда, цель и сохранение

- Команда `cursor [lines=<off|cross|horizontal|vertical>] [labels=<bool>] [highlight=<bool>] [icon=<cross|arrow>] [magnet=<bool>] [magnet-radius=<px>] [view=<id>]`; позиционных аргументов нет, нужен хотя бы один setting-ключ (`cursor` и `cursor view=...` — ошибка); опущенные ключи сохраняют текущие per-view значения.
- Цель — focused view или явный `view=<id>` без переноса фокуса; допустимы только графические view (`plot`/`chart`) с сериями; `empty` и `table` отвергаются. `highlight=` на `Chart` отвергается; любые неизвестные ключи/значения отвергаются атомарно до изменения состояния.
- Настройки хранятся per view в core и в snapshot; default: `lines=off`, `labels=false`, `highlight=true`, `icon=cross`, `magnet=false`, `magnet-radius=12`. Сообщение команды: `cursor: lines=<lines> labels=<bool> highlight=<bool> icon=<cross|arrow> magnet=<bool> magnet-radius=<number>`.
- Lifecycle/persistence: при удалении последней серии view возвращается в `empty`, но помнит настройки и сохраняет их при добавлении серии (`series-remove`/`series-add`). Переход view в `table` (`table dataset=`, dataset-only `open place=replace`) сбрасывает настройки в default. Визуальный `open place=replace` сохраняет настройки только при замене графического view (`plot`/`chart`); замена `empty`/`table` даёт default. Snapshot/restore сохраняет настройки per view (восстановленные view нормализуются в `empty`, но помнят курсор); legacy snapshot без полей получает default.
- Read-back настроек в CLI/GUI/MCP откладывается до задачи 3.22 (`status [view=<id>]`); `view-list` остаётся списком view без деталей.

## 6. Vendor-патчи и ограничения

- `ferrochart-plot` (пятнадцатый патч в `VENDOR.md`): `PlotOptions::crosshair_mode` (default `Hidden`) и `PlotOptions::crosshair_style` (default `CrosshairStyle::default()`) заменили булев `crosshair`; переиспользуются `ferrochart_core::interaction::CrosshairMode` и `ferrochart_core::appearance::CrosshairStyle`. Добавлены `Plot::crosshair_mode`/`set_crosshair_mode`, `crosshair_style`/`set_crosshair_style`, `hover_highlight`/`set_hover_highlight` с `Invalidation::Cursor` только при изменении. Overlay рисует линии по стилю, подписи осей и dot; hit-testing и snapping переведены на нарисованную геометрию баров/областей (`Hit.y`, `base`, стековые слои, якорь).
- Шестнадцатый патч (follow-up, `VENDOR.md`): `Chart` получил `cursor_crosshair`/`set_cursor_crosshair` (default `true`) и `cursor_radius`/`set_cursor_radius` (default `f32::INFINITY`), иконка независима от режима, press сохраняет hover-иконку до начала drag (без вспышки `Crosshair`), magnet Y ограничен радиусом в физических px и полосой графика в `emit_crosshair` и `anchor_at`, подпись цены выровнена по `pane.plot.right() + pad`. `PlotOptions` получил `cursor_crosshair` (default `false`) и `cursor_radius_css` (default `6.0`), `Plot::cursor_crosshair`/`set_cursor_crosshair` и `cursor_radius`/`set_cursor_radius`; hover-иконка использует флаг, overlay в magnet при отсутствии цели в радиусе возвращается к указателю. Hit-testing и `snap_at` ограничены радиусом: сортированные и несортированные line — евклидова близость (без неограниченного sorted-X branch), area — полоса + близость по X, scatter — половина символа + радиус, бары/ячейки/waterfall — прямоугольник/расстояние в пределах радиуса, сортированные поиски ограничены. `Plot` рисует подписи при выключенных линиях, форматирует дату/время через `format_crosshair_time` и рисует подписи для обеих видимых Y-осей. Изменённые файлы несут двойной SPDX-заголовок: `ferrochart-core/src/{chart.rs,interaction.rs}` и `ferrochart-plot/src/{plot.rs,hit.rs,interact.rs,draw.rs}`.
- Хост (`vvv-chart`) отображает настройки во vendor-поля: `icon == cross` → `cursor_crosshair`, `magnet-radius` → `cursor_radius`, `highlight` → `hover_highlight` (Plot), `lines`/`labels`/`magnet` → `CrosshairMode`/`CrosshairStyle`; vendor defaults `Chart::cursor_radius = INFINITY` и `PlotOptions::cursor_radius_css = 6.0` перекрываются настройкой view, поэтому действующее значение по умолчанию — `12`.
- Запись о патчах и атрибуции — в `VENDOR.md`; изменённые vendored-файлы сохраняют upstream-атрибуцию и содержат `SPDX-FileCopyrightText: 2026 Paul Bunch (modifications)`.
- Ограничения: `Chart magnet` использует только первую подходящую видимую не-volume price-серию в pane (не volume и не close projection); Y-привязка ограничена радиусом; `Chart` не поддерживает `highlight`; `dot` не является ключом команды и остаётся по умолчанию выключенным; на `Plot` перекрестие/подписи рисуются при активных `lines`/`labels` и наличии якоря (указатель в поле; в magnet при отсутствии цели в радиусе якорь — указатель); при `lines=off` и `labels=false` magnet не действует.
