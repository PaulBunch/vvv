# Курсор и перекрестие vvv

Статус: **реализовано** (2026-12-22); документ — единственный источник истины по семантике курсора. Синтаксис, ключи, значения по умолчанию и примеры команды `cursor` живут в [commands.md](commands.md) §3.5; термины и mapping команд — в [terminology.md](terminology.md) / [terminology.ru.md](terminology.ru.md). Этот файл не дублирует их.

## 1. Два слоя курсора

- **Системная иконка мыши** — `CursorIcon` вендора (`Default`, `Crosshair`, `Grab`, `Grabbing`, `EwResize`, `NsResize`, `Pointer`, `Move`), возвращается движком в `InputResult.cursor` и применяется UI (`apply_cursor`) по региону и жесту.
- **Нарисованное перекрестие** — overlay-слой движка (`Chart`/`Plot`): пунктирные линии, подписи координат и (на `Plot`) hover-highlight.

`off` управляет обоими слоями в обычном режиме просмотра: перекрестие не рисуется, иконка `Crosshair` не показывается; иконки осей (`EwResize`/`NsResize`), панорамирования (`Grabbing`/`Grab`) и объектов (`Pointer`/`Move`) остаются активными. Активный drawing-жест `Chart` сохраняет свою `Crosshair`. `follow`/`magnet` показывают `Crosshair` над полем графика, когда указатель не над интерактивным элементом: на `Plot` найденный hover-элемент даёт `Pointer`, на `Chart` drawing — `Pointer`/`Move`.

## 2. Режимы и стиль

| Режим    | Смысл                                                               |
| :------- | :------------------------------------------------------------------ |
| `off`    | По умолчанию. Перекрестие и иконка `Crosshair` выключены.           |
| `follow` | Перекрестие следует за указателем без привязки к данным.            |
| `magnet` | Перекрестие притягивается к ближайшему нарисованному элементу/слою. |

Названия фиксированы: `off | follow | magnet` (алиасов нет). Настройки хранятся per view: `mode=off` (по умолчанию), `labels=true`, `lines=cross|horizontal|vertical`, `highlight=true` (Plot only). `labels=<bool>` включает подписи координат на осях; `lines=` задаёт форму перекрестия; `highlight=<bool>` включает подсветку hover-элемента на `Plot` и на `Chart` отвергается. Ключ `dot` не вводится: vendor `dot` остаётся по умолчанию выключенным, а подсветка данных принадлежит `highlight`.

`mode=` в команде обязателен; опущенные `labels=`, `lines=` и `highlight=` сохраняют текущие per-view значения.

## 3. Поведение по движкам

- **Chart (OHLC).** Режимы отображаются на vendor-режимы: `off→Hidden`, `follow→Normal`, `magnet→Magnet`.
  - `follow` (`Normal`): Y следует за указателем, X привязан к центру бара под указателем (дискретная временная шкала).
  - `magnet` (`Magnet`): X — центр бара; Y — ближайшее из O/H/L/C этого бара по пиксельному расстоянию для первой видимой не-volume price-серии в pane (порога расстояния нет). Если бара/нормы для привязки нет, Y остаётся у указателя.
  - Стиль `CrosshairStyle { vertical, horizontal, labels, dot }`; вертикальная линия проходит по всем pane, горизонтальная — по pane под указателем. Подписи цены/времени рисуются только при `labels=true` и включённой оси (`appearance.price_axis`/`time_axis`); скрытая ось подавляет свою подпись. `dot` остаётся выключенным. `highlight` на `Chart` не применяется.
- **Plot (generic).** Узкий vendor-патч реализован: режим и стиль перекрестия, follow по указателю, magnet по нарисованной геометрии, подписи и hover-highlight.
  - `follow` (`Normal`): пунктирные линии по `lines` в позиции сырого указателя внутри поля графика.
  - `magnet` (`Magnet`): якорь на ближайшем видимом нарисованном элементе/слое (точка линии/области, бар/ячейка, waterfall) без порога hover-допуска; при попадании в стековый слой выбирается слой под указателем. При отсутствии видимых данных перекрестие не рисуется.
  - Подписи (`labels`): X-подпись под полем на оси X, если ось X видима; Y-подпись на правой оси значений, а если правая скрыта — на левой (если скрыты обе, подписи Y нет). Формат берётся из форматтера оси (`AxisFormat`; для категорий — имя категории), цвета — `theme.crosshair_label_bg/text`; скрытая ось подпись не рисует. При `labels=false` линии остаются.
  - `highlight` (`hover_highlight`) — независимая от режима подсветка найденного hover-элемента: ореол/символ для точек, заливка для баров/ячеек. Она использует hover hit-testing с допусками и может показываться даже при `mode=off`.
  - `dot` не вводится; текущее значение `style.dot` сохраняется (по умолчанию выключено).

## 4. Нарисованная геометрия и magnet

Hit-testing и magnet следуют **нарисованной** позиции, а не сырым значениям серий:

- стековые бары/области отдают слой running sum, на который попал указатель, и владеющую серию (`Hit.mark`);
- `Hit.y` — верхняя нарисованная граница слоя (running-sum end для стека; значение серии для обычного бара/области), а не середина прямоугольника и не сырое значение;
- `base` задаёт нижнюю границу/полосу слоя и меняет геометрию выбора и попадания; верхняя граница значения остаётся значением серии; будущий `y_scale` применяется к обеим границам;
- `Hit.pos` — нарисованный якорь: точка для line/scatter, верхняя грань для баров/областей (X — центр слота/точки, Y — верхняя нарисованная граница), центр для ячейки/waterfall;
- magnet ищет ближайший видимый нарисованный элемент/слой без hover-допуска (`snap_shape`); при отсутствии видимых данных перекрестие не рисуется.

Отдельный hover hit-testing с пиксельными допусками обслуживает hover-highlight и клики и не является режимом magnet: сортированные line — ближайший по X в пределах 6 CSS px; сортированные area — ближайший по X в пределах 6 CSS px и внутри полосы; несортированные — около 16 CSS px (area дополнительно внутри полосы); scatter — половина символа + 6 CSS px; бары/ячейки — попадание в прямоугольник; touch добавляет 8 CSS px.

## 5. Команда, цель и сохранение

- Команда `cursor mode=off|follow|magnet [labels=<bool>] [lines=<cross|horizontal|vertical>] [highlight=<bool>] [view=<id>]`; позиционных аргументов нет, допустимы только эти ключи и селектор `view=`.
- Цель — focused view или явный `view=<id>` без переноса фокуса; допустимы только графические view (`plot`/`chart`) с сериями; `empty` и `table` отвергаются (нет графика, нет принятого-и-проигнорированного). `highlight=` на `Chart` отвергается; любые неизвестные ключи/значения отвергаются атомарно до изменения состояния.
- Настройки хранятся per view в core и в snapshot; default: `off`, `labels=true`, `lines=cross`, `highlight=true`. Сообщение команды: `cursor: mode=<mode> labels=<bool> lines=<lines> highlight=<bool>`.
- При удалении последней серии view возвращается в `empty`, но помнит настройки и сохраняет их при добавлении серии (`series-remove`/`series-add`). Переход view в `table` (`table dataset=`, dataset-only `open place=replace`) сбрасывает настройки в default. Визуальный `open place=replace` сохраняет настройки только при замене графического view (`plot`/`chart`); замена `empty`/`table` даёт default. Snapshot/restore сохраняет настройки per view (восстановленные view нормализуются в `empty`, но помнят курсор); legacy snapshot без полей получает default.
- Read-back настроек в CLI/GUI/MCP откладывается до задачи 3.22 (`status [view=<id>]`); `view-list` остаётся списком view без деталей.

## 6. Vendor-патчи и ограничения

- `ferrochart-plot` (пятнадцатый патч в `VENDOR.md`): `PlotOptions::crosshair_mode` (default `Hidden`) и `PlotOptions::crosshair_style` (default `CrosshairStyle::default()`) заменили булев `crosshair`; переиспользуются `ferrochart_core::interaction::CrosshairMode` и `ferrochart_core::appearance::CrosshairStyle`. Добавлены `Plot::crosshair_mode`/`set_crosshair_mode`, `crosshair_style`/`set_crosshair_style`, `hover_highlight`/`set_hover_highlight` с `Invalidation::Cursor` только при изменении. Overlay рисует follow/magnet, линии по стилю, подписи осей и dot; hover-курсор показывает `Crosshair` только при режиме не `Hidden`. Hit-testing и snapping переведены на нарисованную геометрию баров/областей (`Hit.y`, `base`, стековые слои, якорь). Изменены `plot.rs`, `hit.rs`, `shapes.rs`, `draw.rs`, `interact.rs`; все файлы несут двойной SPDX-заголовок.
- `ferrochart-core/src/interaction.rs`: `Chart::hover_cursor` учитывает режим через `crosshair_shown()` (`Hidden` не показывает `Crosshair`); файл несёт двойной SPDX-заголовок.
- Запись о патче и атрибуции — в `VENDOR.md`; изменённые vendored-файлы сохраняют upstream-атрибуцию и содержат `SPDX-FileCopyrightText: 2026 Paul Bunch (modifications)`.
- Ограничения: `Chart magnet` использует только первую подходящую видимую не-volume price-серию в pane (не volume и не close projection); порога расстояния нет; `Chart` не поддерживает `highlight`; `dot` не является ключом команды и остаётся по умолчанию выключенным; на `Plot` подписи и перекрестие рисуются только при наличии якоря (`follow` внутри поля или успешный `magnet`).
