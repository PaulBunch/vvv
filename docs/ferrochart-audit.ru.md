# Аудит FerroChart 0.6.0 и выравнивание архитектуры vvv

Документ фиксирует результаты Stage 1.a: разбор полного апстрима FerroChart, сопоставление его возможностей с требованиями vvv, решение по хосту UI и по составу завендоренных крейтов.

Источник аудита: `ferrochart-main/` — версия 0.6.0, см. `CHANGELOG.md` и корневой `Cargo.toml`. Оглавление документации апстрима: `ferrochart-main/docs/book/src/SUMMARY.md`. Англоязычные документы vvv ссылаются на этот файл как `docs/ferrochart-audit.ru.md (RU)`.

## 1. Состав апстрима и решение по вендорингу

Апстрим — workspace из 12 библиотечных крейтов и трёх примеров. Границы крейтов:

| Крейт                    | Назначение                                                                     | Ключевой публичный API                                          |   Завендорен    |
| :----------------------- | :------------------------------------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------ | :-------------: |
| `ferrochart-core`        | Платформенно-независимое ядро финансового графика: данные, шкалы, раскладка, ввод, LOD, `Frame`                                  | `Chart`, `ChartOptions`, `SeriesKind`, `TimeScale`, `PriceScale`, `InputEvent`, `Frame`, `Renderer`, `DrawingManager`, `plugin` |       да        |
| `ferrochart-plot`        | Нефинансовые графики: числовая, логарифмическая, категориальная и датовая оси; линии, области, scatter, бары, waterfall, heatmap | `Plot`, `PlotOptions`, `AxisOptions`, `MarkData`, `MarkKind`, `RuleOptions`, `LabelOptions`, `PlotEvent`, `compute`             |       да        |
| `ferrochart-text`        | Загрузка шрифтов, измерение текста, глифовый атлас                             | `TextEngine`, `TextMeasurer`, `BUNDLED_FONT`                    |       да        |
| `ferrochart-render-cpu`  | CPU-рендерер `Frame` через `tiny-skia`                                         | `CpuRenderer`                                                   |       да        |
| `ferrochart-render-wgpu` | GPU-рендерер `Frame` через `wgpu` (surface и offscreen)                        | `GpuContext`, `WgpuRenderer`, `SharedResources`, `GpuSeries`    |       да        |
| `ferrochart-winit`       | Desktop-хост: окно, event loop, преобразование winit-событий, цикл перерисовки | `show`, `run`, `ChartApp`, `InputConverter`, `WindowOptions`    |       нет       |
| `ferrochart-indicators`  | Инкрементальные технические индикаторы для `Chart`                             | `sma`, `ema`, `boll`, `rsi`, `macd`, `atr`, `adx` и др.         |  нет (Stage 3)  |
| `ferrochart-orderflow`   | Footprint, heatmap и TPO по сделкам/стакану, GPU-шейдеры                       | `append_trades`, `append_depth`, `append_bars`, типы order-flow | нет (вне scope) |
| `ferrochart-wasm`        | WASM/JS-биндинги (`@ferrochart/core`)                                          | JS API                                                          |       нет       |
| `ferrochart-py`          | Python-биндинги (PyPI)                                                         | Python API                                                      |       нет       |
| `ferrochart-ffi`         | C ABI для C/C++/C#                                                             | FFI API                                                         |       нет       |
| `ferrochart-bench`       | Стенд бенчмарков                                                               | —                                                               |       нет       |

Решение по составу:

- **Завендорен только `ferrochart-plot`** — прямой зависимости нужен лишь `ferrochart-core`, который уже был в `vendor/ferrochart`.
- `ferrochart-winit`, `-indicators`, `-orderflow`, `-wasm`, `-py`, `-ffi`, `-bench` не вендорятся: хост остаётся `egui` (см. §5), индикаторы и order-flow не нужны до Stage 3 и вообще не входят в требования, биндинги не нужны single-binary приложению.
- Примеры, бенчмарки, тесты, золотые изображения и proptest-регрессии удалены из добавленного крейта; `dev-dependencies`, нужные только для удалённых тестов/бенчей, убраны. `proptest` и `ferrochart-core` с feature `testing` сохранены, потому что их используют unit-тесты и doctest'ы внутри `src/`.

## 2. Что умеет каждый крейт

### 2.1 `ferrochart-core`

Ядро — не «просто рисовалка», а полный финансовый чарт:

- **Данные**: колоночные `ValueColumns { time, value, color }`, `OhlcColumns`, `BarUpdate`, `TimeIndex`, `ChangeLog`, LOD-пирамида уже находящихся в памяти данных. Время — UTC-миллисекунды; часовые пояса влияют только на подписи.
- **Шкалы**: `TimeScale` отображает _логический индекс бара_ (дискретная ось, скользящая по времени), а не непрерывное время; `PriceScale` — линейная, логарифмическая, процентная и indexed-to-100, слева или справа.
- **Панели**: `add_pane(PaneOptions)`, main pane, volume/индикаторные панели, пропорции.
- **Серии**: `SeriesKind::{Candlestick, OhlcBar, HeikinAshi, Line, Area, Baseline, Histogram, Points, Band, Volume, Custom, Kagi, PointFigure}` плюс transform-серии Renko, Range bars, Kagi, Point & Figure.
- **Поверх финансового графика**: индикаторы (`add_indicator`), bands между сериями, price lines, markers (включая иконки и badge-ы), bar flags.
- **Рисование**: `DrawingManager` с 29 встроенными инструментами (trend line, ray, rectangle, fib, pitchfork, patterns, позиции и т.д.), якоря — `(time, price)`, интерактивное создание/перетаскивание/undo-redo.
- **Плагины**: layer plugins (водяные знаки, подсветка сессий), custom series с нативной GPU-отрисовкой, transform plugins.
- **Синхронизация**: `SyncGroup`/`SyncMessage` синхронизирует crosshair, видимый диапазон времени и (опционально) drawings между чартами.
- **Ввод**: `InputEvent` (pointer down/move/up/cancel/leave, wheel, pinch, key, double click), `Chart::handle_input -> InputResult { consumed, cursor }`, `CrosshairMode::{Normal, Magnet, Hidden}`, кинетический скролл, touch/pen.
- **События**: `ChartEvent::{CrosshairMove, Click, VisibleRangeChanged, NeedMoreHistory, Drawing*, MarkerHover, Warning, Sync}`. События crosshair и диапазона коалесцируются, очередь не растёт.
- **`Frame`**: три слоя (`Background` — сетка, `Main` — серии и оси, `Overlay` — crosshair), `DrawCmd` (`Series`, `Rects`, `Lines`, `Polyline`, `Polygon`, `Text`, `Icon`, `Custom`), пулы примитивов, ревизии слоёв для кэширования, `Invalidation`, `Reveal`.
- **Состояние**: `state` + feature `serde` для сохранения/восстановления.

Ограничения для vvv: `Chart` умеет только время-по-барам и цену. Произвольный числовой X, X–Y scatter, категориальная ось, логарифмический X и датовая ось как _непрерывная_ — не его модель. Это компенсирует `ferrochart-plot`.

### 2.2 `ferrochart-plot`

Универсальный (нефинансовый) график, который производит тот же `Frame`, что и `Chart`:

- **Оси**: `AxisKind::{Linear, Log, Category}`; для X дополнительно `AxisFormat::{Auto, Fixed, Percent, Compact, Date { utc_offset_min }}`; левая и правая Y-оси; `AxisRange::{Auto, Fixed}`; `inverted`, `visible`, `grid`, `title`, `locked`.
- **Метки (marks)**: `MarkKind::{Line, Area, Scatter, Bars, Waterfall, Cells}`. `MarkData` — колонки `x`, `y`, опциональные `y0`, `value`, `size`, `color`, `step`, `label`. Есть stacked/grouped bars, горизонтальные бары, color scales, value labels, heatmap-ячейки.
- **Правила и подписи**: `RuleOptions` — линия на значении оси или полоса между `value..to` (это готовые горизонтальные/вертикальные линии и зоны в логических координатах); `LabelOptions` — текст/иконка в точке данных.
- **Вычисления**: `compute::{histogram, kde, cumsum, quantiles, Bins, Histogram}` — гистограммы, KDE, накопленные суммы, квантили.
- **Интерактивность**: `Plot::handle_input` с теми же `InputEvent`/`InputResult`, pan/zoom, kinetic, масштабирование перетаскиванием оси, double click fit, pinch/touch, crosshair (`PlotOptions.crosshair`), hover highlight, `hit_test`, `PlotEvent::{Hover, Click, ViewChanged}`, `value_to_px`/`px_to_value`.
- **Производительность**: `set_data`/`append`/`update_last`; для отсортированных линий — построчная (по пиксельным колонкам) децимация с сохранением экстремумов; hit-testing без аллокаций; `build_frame` переиспользует `Frame` и scratch-буферы.
- **Чего нет**: панелей, drawing-tools (trend line, fib и т. п.), изображений-подложек, transform-серий. Для них есть `Chart` (финансовый контекст) либо собственный слой `vvv-chart`.

`Plot` — это ровно то, чего не хватало vvv: непрерывный числовой X, X–Y, категориальная и логарифмическая оси, бары и гистограммы на общей модели.

### 2.3 `ferrochart-text`, `ferrochart-render-cpu`, `ferrochart-render-wgpu`

- `ferrochart-text`: `TextEngine`, `TextMeasurer`, `add_fallback_font`; встроен subset JetBrains Mono (`BUNDLED_FONT`), остальные шрифты подключает хост.
- `ferrochart-render-cpu`: `CpuRenderer` рисует `Frame` в pixmap `tiny-skia`; используется как fallback без GPU и в headless/CLI.
- `ferrochart-render-wgpu`: `WgpuRenderer` с surface- и offscreen-режимами; `GpuContext::headless()`; кэш фонового/основного слоёв по ревизиям; данные серий лежат в GPU-буферах чанками, при pan/zoom перезагружаются только изменившиеся диапазоны; `read_pixels`, `offscreen_texture`, `offscreen_view`, `register_series` для нативных серий.

### 2.4 `ferrochart-winit`

Тонкий desktop-хост:

- `run(WindowOptions, Chart, ChartApp)` создаёт окно и wgpu-surface, сам создаёт `WgpuRenderer`, переводит winit-события в `InputEvent`, вызывает `Chart::handle_input`, `build_frame`, `render`, доставляет `ChartEvent` в `ChartApp::on_event`, умеет будить `update` по таймеру.
- `InputConverter` — преобразование winit-событий отдельно, для хостов со своим event loop.
- `show(Chart)` — окно с настройками по умолчанию.
- Курсоры `CursorIcon -> winit::window::CursorIcon` задаются хостом.
- **Важно**: `run` работает только с `Chart`, не с `Plot`. Текстового ввода, IME, виджетов, панелей, таблиц, диалогов и clipboard в нём нет.

### 2.5 Остальные крейты

- `ferrochart-indicators`: 30+ инкрементальных индикаторов, завязаны на `Chart` и `OhlcColumns`; полезны на Stage 3 (правила/статистика), но не нужны Stage 1–2.
- `ferrochart-orderflow`: footprint/heatmap/TPO, GPU compute shader; предметно вне текущего scope.
- `ferrochart-wasm` / `-py` / `-ffi`: биндинги; `wasm` и `py` тянут `testing`-feature ядра ради демо-данных. Не нужны single-binary приложению.
- `ferrochart-bench`: criterion-стенд; не библиотека.

## 3. Модель осей, серий, интерактивности и `Frame`

### 3.1 Оси и соответствие `docs/spec.md`

| Требование spec.md                               | `ferrochart-core` (`Chart`)               | `ferrochart-plot` (`Plot`)                                         | Вывод для vvv |
| :----------------------------------------------- | :---------------------------------------- | :----------------------------------------------------------------- | :------------ |
| Continuous X (числовой, без времени)             | нет                                       | `AxisKind::Linear` + `AxisFormat::Auto/Fixed/Percent/Compact`      | `Plot`        |
| Continuous X (время, интервалы сохраняются)      | нет: время дискретизируется в индекс бара | `AxisKind::Linear` + `AxisFormat::Date`                            | `Plot`        |
| Discrete / indexed X (рыночные бары, гэпы сжаты) | да: `TimeScale` + `TimeIndex`, шаг бара, логические индексы | `AxisKind::Category` (слоты 0..N-1) | `Chart` для OHLC; `Plot` для категорий |
| Two continuous axes (X–Y, scatter, phase plots)  | нет                                       | `Linear/Log` на X и Y, `MarkKind::Scatter/Line`                    | `Plot`        |
| Categorical X                                    | нет                                       | `AxisKind::Category` (+ категориальная Y для горизонтальных баров) | `Plot`        |
| Log Y                                            | `PriceScaleMode::Logarithmic`             | `AxisKind::Log`                                                    | оба           |
| Log X                                            | нет                                       | `AxisKind::Log`                                                    | `Plot`        |
| Изменяемое форматирование подписей               | встроенное финансовое + `price_precision` | `AxisFormat::{Auto, Fixed, Percent, Compact, Date}`                | `Plot`        |

Следствие: текущая реализация `vvv-chart` использует `Chart` с `SeriesKind::Line` и подставляет `time = 0..N-1`, то есть эмулирует числовой X дискретной осью. Это и есть причина подписей `00:00:00` и потери реальных `x`-значений. Штатное решение — `Plot` с `AxisKind::Linear` и `AxisFormat::Auto` для числовых данных, `Date` для времени, `Category` для категорий.

### 3.2 Серии

| Класс            | `Chart` (`SeriesKind`)                            | `Plot` (`MarkKind`)                                   |
| :--------------- | :------------------------------------------------ | :---------------------------------------------------- |
| Line / area      | `Line`, `Area`, `Baseline`, `Points`              | `Line`, `Area`                                        |
| Scatter          | `Points` (время/цена)                             | `Scatter` (произвольные X–Y, размеры, цвета, подписи) |
| Bars / histogram | `Histogram`, `Volume`                             | `Bars`, `Waterfall`, `Cells` (heatmap)                |
| OHLC             | `Candlestick`, `OhlcBar`, `HeikinAshi` + transform-серии (Renko, Range, Kagi, P&F) | нет                  |
| Дополнительно    | bands, price lines, markers, drawings, indicators | rules, labels, color scales, stacked/grouped bars     |

Для Stage 1–2 это закрывает линии, области, scatter, бары, гистограммы, heatmap и (через `Chart`) свечи с объёмом без собственных геометрических модулей.

### 3.3 Интерактивность

Оба движка принимают один и тот же `InputEvent` и возвращают `InputResult { consumed, cursor }`:

- перетаскивание в области графика — pan; отпускание с движением — kinetic scrolling;
- колесо/пинч — zoom вокруг курсора; колесо над осью или Alt+wheel — масштаб оси;
- перетаскивание оси — изменение масштаба; double click по оси — сброс;
- стрелки/Home/End — навигация; touch/pen с отдельными порогами;
- crosshair с подписями на осях; в `Chart` — режимы Normal/Magnet/Hidden;
- hit-testing: `Plot::hit_test`, `PlotEvent::Hover/Click` (mark, index, x, y, экранная позиция); в `Chart` — `ChartEvent::Click` с `ClickTarget` (series/marker/drawing) и `MarkerHover`;
- курсоры: `CursorIcon::{Default, Crosshair, Grab, Grabbing, EwResize, NsResize, Pointer, Move}`. Хост обязан сам применить `InputResult.cursor` к окну.

Для vvv это означает: не нужно писать собственную математику pan/zoom, hit-testing и crosshair. `vvv-ui` остаётся только преобразование событий `egui` в `InputEvent` и обратное применение курсора. Текущие ручные `zoom 1.25` / `pan dx` по клавишам в `vvv-ui` — временная замена; их место занимает `handle_input`, а текстовые команды остаются как программный/CLI-путь.

Клавиатурная навигация для time-chart живёт в `ferrochart-core`. В `ferrochart-plot` её не было, поэтому task 1.12 добавила в `interact.rs` отдельную минимальную реализацию той же семантики: стрелки панорамируют X на 10 % и масштабируют его от правого края, Home/End ставят первое/последнее значение (extents марок; для категориальной оси — все категории) к соответствующему краю с сохранением span. Крейты остаются независимыми; общий helper можно рассмотреть позже, если дублирование станет проблемой или изменения будут отправлены в upstream.

### 3.4 Модель отрисовки (`Frame`)

`Frame` — плоский список команд с тремя слоями и ревизиями:

- `Background`: фон и сетка;
- `Main`: серии и оси;
- `Overlay`: crosshair, hover-подсветка, временные элементы.

Для `Chart` серии не разворачиваются в примитивы: команда `Series` ссылается на колонки через `ChartDataView`, а рендерер читает их напрямую и загружает на GPU только изменившиеся диапазоны. Для `Plot` кадр состоит из немедленных примитивов (`Rects`, `Lines`, `Polyline`, `Text`, `Icon`), поэтому он рисуется любым рендерером с `ChartDataView::empty()`.

Ревизии слоёв позволяют GPU-рендереру кэшировать фон и основную часть, перерисовывая только overlay при движении crosshair. `Invalidation` сообщает хосту, нужен ли новый кадр; `Reveal` — постепенное появление данных.

Практические следствия:

- Один `Chart`/`Plot` на один рендерер: пересоздание объекта сбрасывает ревизии и ломает кэш (в текущем `vvv-chart` это уже учтено для `Chart`).
- `build_frame` и `render` — два шага; `build_frame` требует `TextMeasurer` от рендерера.
- Данные `Plot` живут в `MarkData` внутри `Plot`; повторный `set_data` каждый кадр — лишние аллокации и потеря внутренних индексов/LOD-состояния. Данные ставятся один раз (или при изменении файла), viewport меняется через `set_view` / `handle_input`.

## 4. Покрытие требований vvv и пробелы

Закрывается штатно:

- числовой/логарифмический/категориальный/датовый X, X–Y, линии, области, scatter, бары, гистограммы, heatmap — `ferrochart-plot`;
- свечи, OHLC-бары, объём, индикаторы, bands, price lines, markers, drawing-tools, panes, синхронизация — `ferrochart-core::Chart`;
- pan/zoom/kinetic/touch/оси, hit-testing, crosshair, события — оба движка;
- LOD: `Chart` — пирамида в памяти + GPU-чанки; `Plot` — децимация по пиксельным колонкам;
- GPU + CPU fallback, headless-рендер, одинаковые пиксели — `render-wgpu` + `render-cpu`;
- сохранение состояния `Chart` — feature `serde`.

Не закрывается и остаётся за `vvv-chart` / `vvv-core`:

- **Screenshot-overlay**: в `Frame` нет команды изображения (иконки клиппятся только в круг/квадрат маркера). Нужен собственный слой `vvv-chart` или композиция в `egui`; якоря — через `value_to_px`/`px_to_value` `Plot`.
- **Явная модель оси в `vvv-core`**: сейчас `Series` — просто `Vec<Point>`, тип оси нигде не хранится. Нужен `AxisKind` + колоночное хранение + типизированные якоря аннотаций.
- **Аннотации на дискретной рыночной оси**: `Plot`-правила принимают `f64` в единицах оси; при prepend категорий числовой индекс сдвигается. Для рыночного дискретного X надёжнее `Chart` drawings с якорем `(time, price)`; для непрерывного X/даты `Plot`-правила уже безопасны, если в них лежит сам `x`/timestamp. Для категорий нужно хранить имя категории и пересчитывать индекс при отрисовке.
- **Панели для `Plot`**: у `Plot` нет панелей; несколько серий — это несколько marks с левой/правой осью. Несколько панелей — либо `Chart` (финансовый сценарий), либо несколько `Plot` + синхронизация видимого диапазона на уровне `vvv-chart`.
- **Индикаторы и правила Stage 3**: `ferrochart-indicators` можно вендорить позже, когда появится задача правил/статистики; сейчас не нужен.

## 5. `egui` (`eframe`) против нативного `winit`

### 5.1 Критерии

| Критерий                                          | `egui` / `eframe` (текущий `vvv-ui`)                                                                                                    | `ferrochart-winit`                                                                                                    |
| :------------------------------------------------ | :-------------------------------------------------------------------------------------------------------------------------------------- | :-------------------------------------------------------------------------------------------------------------------- |
| Обработка ввода                                   | `egui::Event` -> `InputEvent`; преобразование ~150–200 строк, как в `examples/egui`; pointer capture, wheel/pinch, DPI и IME уже в egui | готовый `InputConverter` и цикл `run`, но только для `Chart`; для `Plot` нужен свой хост                              |
| Системные курсоры                                 | `InputResult.cursor` -> `egui::CursorIcon` -> `ctx.set_cursor_icon`; полный набор в egui                                                | `InputResult.cursor` -> `winit::window::CursorIcon`; уже реализовано внутри `run`, но недоступно для произвольного UI |
| Командная строка `:` (Helix-style)                | готовый `TextEdit`: фокус, выделение, clipboard, IME, история; в `vvv-ui` уже реализованы кандидаты и detail-card                       | нет текстового редактора; нужен свой ввод, IME, clipboard, обработка модификаторов и фокуса                           |
| Кастомные оверлеи/аннотации                       | `egui::Area`/`Painter`/текстуры/картинки, z-order, hit-testing виджетов; удобно для tooltip, легенд, screenshot-подложки                | только `Frame` движка; любые UI-оверлеи — вручную поверх wgpu-surface                                                 |
| Панели Stage 2–4 (таблицы, настройки, инспекторы) | `SidePanel`, `TopBottomPanel`, `ScrollArea`, `Grid`, `TableBuilder` (egui_extras), диалоги, вкладки, accessibility                      | всё с нуля; фактически потребуется встроить egui/iced, после чего `ferrochart-winit` становится лишним                |
| Screenshot-оверлей и скриншоты                    | композиция изображения и текстуры чарта в `egui`; `ViewportCommand::Screenshot`; просто                                                 | нужен собственный compositor/readback и UI для выбора/масштабирования                                                 |
| Интеграция с `wgpu`                               | `eframe` уже владеет device; upstream-пример делит его с `WgpuRenderer` и рисует через `egui_wgpu::CallbackTrait`                       | собственный surface и device; с egui не делится                                                                       |
| Стоимость поддержки                               | один UI-стек на всё приложение                                                                                                          | второй UI-стек или отказ от панелей/таблиц/текстового ввода                                                           |
| Зрелость для задачи                               | высокая: прогрессивный UI, панели, таблицы, диалоги                                                                                     | минимальный хост-хелпер, не UI-фреймворк                                                                              |

### 5.2 Что уже проверено на практике

- В апстриме есть рабочий `examples/egui`: `Chart` живёт в приложении, рендерится offscreen в текстуру, `egui_wgpu` paint callback выводит её в кадр; `egui`-события преобразуются в `InputEvent`, курсор применяется через `ctx.set_cursor_icon`. Пример включает боковую панель, живой поток, индикаторы и screenshot-режим.
- `ferrochart-winit::run` предоставляет окно и ввод, но его API принимает `Chart`, а не `Plot`. Для `Plot` пришлось бы писать свой event loop и весь UI поверх winit.
- Текущий `vvv-ui` уже построен на `eframe` и содержит командную строку `:`, popup кандидатов, detail-card, status bar, clipboard и обработку `Esc`/`Tab`/`Ctrl+N/P`. Перенос этого на winit — переписывание без выигрыша.

### 5.3 Решение

**Оставляем `egui`/`eframe` как единственный UI-хост.** `ferrochart-winit` не вендорим.

Обоснование:

1. `ferrochart-winit` — не UI-фреймворк, а обвязка «окно + `Chart` + wgpu». Все требования vvv вне чарта (командная строка, панели, таблицы, настройки, screenshot-оверлей, диалоги, clipboard/IME) в нём отсутствуют.
2. `Plot` не поддерживается хостом `run`; при выборе winit всё равно понадобился бы собственный хост, то есть двойная работа.
3. `egui` уже даёт нужный текст и панели, а ввод/курсоры преобразуются тонким слоем (`InputResult.cursor -> egui::CursorIcon`), как в upstream-примере.
4. `eframe` использует winit внутри; отдельный `ferrochart-winit` не даёт ничего, кроме дублирования окна и event loop.

Отдельно фиксируем улучшение на будущее: текущий `vvv-chart` забирает кадр через `rgba()` readback и загружает `egui`-текстуру. Для прототипа это допустимо, но дороже. Целевая схема — разделить `eframe`'s `wgpu::Device` с `WgpuRenderer` и рисовать через `egui_wgpu::CallbackTrait` (как в upstream `examples/egui`), с текстурным fallback для CPU-бэкенда. Это задача Stage 1 (Continued), а не блокер Stage 1.a.

## 6. Пересмотр архитектуры vvv

### 6.1 Текущие границы и найденное дублирование

Ниже — состояние **на момент аудита**. Актуальный статус каждой рекомендации — в §6.4; закрытые пункты помечаются `(устранено)`.

`vvv-core` — состояние, CSV, команды, `Point`/`Series`/`Viewport`/`Annotation`. ~~Проблема: модель оси неявная, `Series` хранит только `Vec<Point>`, аннотации — `f64` без типа якоря.~~ (устранено в task 1.1: `AxisKind`/`KeyKind`, `Series` хранит тип оси и доменного ключа, аннотации — типизированные `Anchor`; см. §6.4).

`vvv-chart` — одновременно «адаптер данных» и «владение рендерером». Найденное лишнее:

- `ChartViewport` полностью дублирует `vvv_core::Viewport` и нигде не используется, кроме собственного теста; `summary()` — диагностический текст, не адаптер. (устранено в task 1.2)
- `render_series` при каждой перерисовке (панорама, зум, изменение размера) заново собирает `Vec<i64>` времени и `Vec<f64>` значений и вызывает `set_data`, хотя данные не меняются. Это прямое нарушение требования «allocation-light pan/zoom» и главная причина, почему текущая схема не масштабируется на сотни тысяч точек. (устранено в task 1.2: `PlotView` ставит данные только при смене `data_generation`)
- `visible_span` вручную вычисляет диапазон индексов, который движок умеет считать сам по viewport/`set_view`. Дублирование логики. (устранено в task 1.2)
- `Chart` с `time = 0..N-1` эмулирует числовой X; из-за этого теряются реальные `x`, а подписи становятся временными. Это не адаптер, а обход отсутствия `Plot`. (устранено в task 1.2: `PlotView` передаёт реальные X и датовую ось в UTC-мс)

Важно: `vvv-chart` не переписывает FerroChart. Оси, серии, pan/zoom, hit-testing, LOD/децимация и рендеринг остаются в завендоренных крейтах. Дублируются только тип viewport, вычисление видимого диапазона и неэффективное преобразование данных; после интеграции `Plot` останется тонкий слой сопоставления доменных колонок, аннотаций и жизненного цикла view/рендерера.

`vvv-ui` — `eframe`, командная строка, отрисовка текстуры, ручные `zoom`/`pan` по клавишам. После перехода на `Plot` ручная навигация заменяется `handle_input`; UI оставляет только преобразование событий, курсор и команды.

`vvv-app` — CLI/headless; изменений не требует.

### 6.2 Целевые границы

```text
vvv-core
  • canonical columns: x/y (f64), optional OHLC, domain keys
  • AxisKind: Continuous | DiscreteIndexed | Category | Xy
  • typed annotation anchors: x/timestamp/category key
  • commands, sessions, stats/rules later
        │ borrowed columns / prepared slices
        ↓
vvv-chart
  • Renderer: backend selection, frame draw, RGBA/offscreen access
  • PlotView: one Plot + MarkIds; set_data only on data change;
    viewport via set_view; handles PlotEvent/Hit
  • ChartView (later): core Chart for OHLC/volume/drawings
  • domain overlays: annotations -> rules/labels; screenshot layer
        │ Frame / events
        ↓
vvv-ui (egui/eframe)
  • input mapping egui -> InputEvent, cursor, command bar, panels
        │ commands
        ↓
vvv-core
```

Ключевые инварианты:

- `vvv-core` не знает про `ferrochart-plot`/`Chart`; хранит только доменные колонки и типизированные якоря.
- `vvv-chart` — единственное место, где доменные данные превращаются в `MarkData`/`SeriesData`. Преобразование выполняется при изменении данных, не при каждом кадре.
- `vvv-ui` не считает pan/zoom/viewport; он передаёт ввод движку и отображает события/курсоры.
- Один `Plot`/`Chart` на рендерер; данные не пересоздаются на кадр.
- Для непрерывного X/даты/категорий — `Plot`; для рыночной дискретной оси с OHLC/объёмом и drawing-tools — `Chart`.

### 6.3 Что удалить/заменить при интеграции `Plot`

- `ChartViewport` и `summary()` — удалить (мёртвый дубль `Viewport`).
- `ChartRenderer::render_series` — заменить на `render_plot`/`PlotView::draw`; `set_data` один раз, `set_view` при навигации.
- `visible_span` — удалить; диапазон считает `Plot`.
- Ручной `zoom`/`pan` по клавишам в `vvv-ui` — заменить на `InputEvent::Key`/`Wheel` в `handle_input`; командные `zoom`/`pan` оставить для CLI/скриптов.
- `render_empty` — оставить только как «пустой `Plot`/`Chart`» для стартового экрана, без отдельной ветки данных.

### 6.4 Статус рекомендаций (на 2026-12-06)

| Рекомендация                                    | Статус                             |
| :---------------------------------------------- | :--------------------------------- |
| Аудит апстрима и решение по хосту `egui`        | `(выполнено)`                      |
| Вендоринг `ferrochart-plot`                     | `(выполнено)`                      |
| Типизированные якоря и `AxisKind` в `vvv-core`  | `(выполнено)` — Stage 1, task 1.1  |
| `PlotView`, `set_data` один раз, удаление `ChartViewport`/`summary`/`visible_span` | `(выполнено)` — Stage 1, task 1.2 |
| Передача ввода в `handle_input`, `InputResult.cursor`, отказ от ручного zoom/pan   | `(выполнено)` — Stage 1, task 1.3 |
| Аннотации через `RuleOptions`/`LabelOptions`    | `(выполнено)` — Stage 1, task 1.4  |
| Децимация и производительность на больших рядах | `(выполнено)` — Stage 1, task 1.5  |
| Zero-copy `egui_wgpu::CallbackTrait`            | `(выполнено)` — Stage 1, task 1.6  |
| UI visual design (user review)                  | `(выполнено)` — Stage 1, task 1.7; визуальный проход утверждён |
| Mechanical UI and Cyrillic annotation text      | `(выполнено)` — Stage 1, task 1.8; токены, метки аннотаций внутри plot, Lilex 2.630 с кириллицей |
| Command-bar UX: Shift+Tab, Helix column order, ghost text, `;` sequences | `(выполнено)` — Stage 1, task 1.9; Shift+Tab, column scroll, ghost/Right, caret-at-end, `;`, Level-2 contract |
| CLI semantics clarity: bare `vvv` GUI, all commands headless             | `(выполнено)` — Stage 1, task 1.10; правило в `--help`, README, `commands.md`, `--stdin` как скрипт команд, подсказки для пути и неизвестной команды (`vvv --help`, затем `vvv help`) |
| Command grammar usability (annotation options)  | `(выполнено)` — Stage 1, task 1.11; `label=` остаётся единственной формой (без позиционного label, `label text` и `-l`), сахар не добавлялся, ускорение ввода — подсказки опций в Stage 2 (task 2.13), решение в `commands.md` |
| Keyboard navigation в vendored `Plot`           | `(выполнено)` — Stage 1, task 1.12; `interact.rs` обрабатывает стрелки/Home/End с семантикой `Chart` |
| Screenshot-overlay                              | `(открыто)` — Stage 2, task 2.10   |

После выполнения задачи статус в этой таблице и маркеры в §6.1 обновляются вместе с кодом. Это предотвращает чтение аудита как описания текущих багов.

## 7. Влияние на ROADMAP

Задачи Stage 1 (Continued), которые теперь решаются штатными средствами:

- **Числовая ось X**: `Plot` + `AxisKind::Linear`/`AxisFormat`; отдельный патч временных подписей `Chart` не нужен.
- **Pointer interaction**: `handle_input` + `InputResult.cursor` + `PlotEvent`/`ChartEvent`; не нужна собственная математика pan/zoom/hit-testing. Клавиатурная навигация сделана vendor-патчем `interact.rs` в `ferrochart-plot` (task 1.12), без bespoke-математики в `vvv-ui`.
- **Pan/zoom на сотнях тысяч точек**: `Plot` с децимацией по пиксельным колонкам и `set_data` один раз; `Chart` — LOD + GPU-чанки.
- **Аннотации**: `Plot` `RuleOptions`/`LabelOptions` для линий/зон/подписей в координатах оси; `Chart` drawings для `(time, price)`; `vvv-core` хранит типизированные якоря.
- **Несколько серий**: несколько `MarkId` на одном `Plot`; левая/правая оси; панели — `Chart` или несколько `Plot` с синхронизацией.

Задачи Stage 2, которые стоит уточнить:

- **Свечи**: использовать `Chart` + `SeriesKind::Candlestick`/`Volume`, а не писать свою геометрию; ось — дискретная по времени.
- **Screenshot-overlay**: в движке нет изображения-подложки; нужен слой `vvv-chart` или композиция `egui`; якоря через `Plot::value_to_px`/`px_to_value`.
- **Multi-panel / X-sync**: `Plot` не имеет панелей; для финансового сценария — `Chart` panes + `SyncGroup`, для универсального — несколько `Plot` с синхронизацией `ViewChanged` на уровне `vvv-chart`.
- **Кэш**: без изменений; `Plot` принимает уже подготовленные колонки.

Влияние на Stage 3–4:

- **Stage 3**: `ferrochart-indicators` можно вендорить при появлении правил с техническими индикаторами; `ferrochart_plot::compute` даёт гистограммы, KDE и квантили; `Chart` drawings — готовые инструменты разметки для рыночной оси; `ChartState` (feature `serde`) — кандидат на сохранение состояния графика.
- **Stage 4**: MCP должен быть тонкой обёрткой над `vvv_core::command` (тот же каталог, парсер и структурированные `Payload`), без отдельной бизнес-логики.

## 8. Связанные документы

- [spec.md](spec.md) — требования и модель осей
- [architecture.md](architecture.md) — слои и поток данных
- [tech-choice.ru.md](tech-choice.ru.md) — обоснование выбора chart-стека (RU)
- [../ROADMAP.md](../ROADMAP.md) — этапы и задачи
- [../vendor/ferrochart/VENDOR.md](../vendor/ferrochart/VENDOR.md) — состав и модификации вендоренного среза
