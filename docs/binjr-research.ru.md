# binjr — исследование CSV/datetime, профилей, workspace и выбора датасетов (RU)

Статус: исследовательская задача (research spike) для пункта 2.1 (`docs/tasks/stage-2.md`). Рабочего (production) кода в этом задании нет; результат — этот документ и черновик схемы профиля парсинга (parsing profile) для `vvv-core`.

## Источник исследования

- Проект: [binjr](https://github.com/binjr/binjr) (Java, JavaFX, Apache-2.0).
- Версия: **v3.31.0** — по верхней записи `CHANGELOG.md` (release от 2026-10-26).
- Снимок: локальный клон `binjr-master/` (каталог от 2026-11-20); commit SHA из [репо на github](https://github.com/binjr/binjr): `67d5da280c2d37b3edbdfce6e7d7e9178b3fb675`.
- Примечание: версия зафиксирована по `CHANGELOG.md`,

Ключевые файлы относительня корневого каталога `binjr-master/`, по которым шло исследование:

- CSV/профили: `binjr-adapter-csv/src/main/java/eu/binjr/sources/csv/…`
  - `data/parsers/CsvParsingProfile.java`, `BuiltInCsvParsingProfile.java`, `CustomCsvParsingProfile.java`, `CsvEventFormat.java`, `CsvEventParser.java`, `CsvParsingProfilesController.java`
  - `adapters/CsvFileAdapter.java`, `CsvFileDataAdapterInfo.java`, `CsvFileAdapterDialog.java`
- Ядро парсинга: `binjr-core/src/main/java/eu/binjr/core/data/indexes/parser/…`
  - `profile/ParsingProfile.java`, `CustomParsingProfile.java`, `BuiltInParsingProfile.java`, `ParsingFailureMode.java`
  - `capture/TemporalCaptureGroup.java`, `CaptureGroup.java`, `NamedCaptureGroup.java`
- Workspace/модель: `binjr-core/src/main/java/eu/binjr/core/data/workspace/…` (`Workspace.java`, `Source.java`, `Worksheet.java`, `Chart.java`, `ChartType.java`, `TimeSeriesInfo.java`, `BindingsHierarchy.java`)
- Источники/серии: `…/data/adapters/…` (`SourceBinding.java`, `TimeSeriesBinding.java`, `SerializedDataAdapter.java`, `ReloadPolicy.java`, `ReloadStatus.java`)
- Профиль-хранилище: `…/controllers/ParsingProfilesController.java`, `…/preferences/UserPreferences.java` (`userLogEventsParsingProfiles`), `…/common/preferences/ReloadableItemStore.java`
- UI-дерево источников: `…/controllers/MainViewController.java` (`buildTreeViewForTarget`, drag-and-drop, `FilterableTreeItem`)

---

## 1. Краткое резюме

Что берём / не берём, одной строкой на пункт (развёрнуто в следующих разделах).

**Берём в vvv (переиспользуемые дизайн-решения):**

1. **Профиль — именованный, сериализуемый, идемпотентный объект** с `name` + `id` и полным набором полей парсинга (разделитель, кавычка, комментарий, заголовок, колонка времени, числовая локаль, режим ошибок).
2. **Явное отделение «как парсить файл» (профиль) от «что показывать» (view/серия)** — профиль сохраняется вместе с источником и переиспользуется.
3. **Два уровня сохранения профиля:** вложенный в workspace/session (для воспроизводимости) и отдельное именованное хранилище (для переиспользования), плюс импорт/экспорт в файл.
4. **Каждая колонка ≠ time — отдельная серия** с `name`, `selected` (видимость) и цветом, присвоенным детерминированно из палитры по имени.
5. **Предпросмотр/тест профиля на образце перед применением** — таблица «строка → разобранные поля» (для vvv это `validate`/`dry-run` в едином командном ядре).
6. **Ограничение числа ошибок парсинга** (у binjr — 1000) с контекстом строка/колонка/значение, чтобы не приводить к аварийному завершению приложения на мусорном файле.
7. **`schema_version` в файле workspace + путь миграции** и tolerant-чтение.
8. **Разделение source (адаптер + параметры) и worksheet (view + состояние графика)** в модели сессии.

**Не берём (Java/JavaFX-специфика или лишняя сложность):**

- Lucene-индекс поверх CSV (`IndexBackedFileAdapter`) — несовместим с моделью «серия в оперативной памяти + LOD» (Stage 2, 2.9).
- Regex-шаблон как _единственный_ механизм datetime — для структурированного CSV проще и безопаснее явный template; regex оставляем как опциональный резервный вариант (fallback).
- `ParsingFailureMode.CONCAT` — склейка многострочных логов, бессмысленна для CSV.
- Тихий `NaN` для нечисловых ячеек — скрывает порчу данных.
- `java.util.prefs` (реестр ОС) как хранилище профилей — vvv хранит версионированный файл.
- XSLT-миграция JAXB — Java-специфика; vvv использует версионированный JSON с явными дефолтами.
- JavaFX-виджеты (TreeView, диалоги, drag-and-drop) — транспорт UI, не переносим.

---

## 2. Parser & profiles

### 2.1 Как binjr парсит CSV

CSV-адаптер — это **специализация лог/событийного конвейера**, а не отдельный табличный парсер. Иерархия:

```
CsvFileAdapter extends IndexBackedFileAdapter<CsvEventFormat, CsvParsingProfile>
   └─ CsvEventFormat (профиль + zoneId + encoding)
        └─ CsvEventParser  (читает InputStream, отдаёт Iterator<ParsedEvent>)
             └─ парсит через Apache Commons CSV (CSVFormat)
```

Каждая **строка = одно событие `ParsedEvent`** с `timestamp` + `Map<String,String>` текстовых полей. Значения полей конвертируются в `double` и индексируются в Lucene (`DoubleDocValuesField`); нечисловое значение → `Double.NaN` (тихо, `logger.trace`).

Разделение ролей (`CsvEventFormat`):

- **Разделитель** — `delimiter`, хранится как escape-строка (`\t`, `,`, `;`, …), перед подачей в Commons CSV декодируется `StringUtils.stringToEscapeSequence`.
- **Кавычка** — `quoteCharacter` (`"` по умолчанию).
- **Маркер комментария** — `commentMarker` (`#` по умолчанию); строки, начинающиеся с него, пропускаются.
- **Заголовок** — `readColumnNames` (bool): если `true`, первая строка = имена колонок (`setHeader()` + `setSkipHeaderRecord(true)`); если `false`, имена синтезируются как `Column N`.
- **Колонка времени** — `timestampColumn` (int, 0-based): из неё берётся строка даты. Значение `-1` = «нет колонки времени» → временем становится синтетическая последовательность (индекс строки), что в терминах vvv есть `DiscreteIndexed` X.
- **Исключённые колонки** — `excludedColumns` (int[]): пропускаются при построении серий.
- **Числовая локаль** — `numberFormattingLocale` + `overrideParsingLocale`: если `true`, числа парсятся `NumberFormat.getNumberInstance(locale)` (запятая как десятичный разделитель), иначе `Double.parseDouble` (точка).
- **Обрезка ячеек** — `trimCellValues`.
- **Кодировка и зона** — `Charset` и `ZoneId` вынесены **отдельно от профиля** (на `CsvEventFormat`), т.к. это свойства файла/пользователя, а не шаблона разбора.

Полный интерфейс профиля (`CsvParsingProfile` → `ParsingProfile`):

```text
ParsingProfile:    profileId, profileName, captureGroups, lineTemplateExpression,
                   onParsingFailure, isBuiltIn

CsvParsingProfile: delimiter, timestampColumn, excludedColumns, readColumnNames,
                   numberFormattingLocale, quoteCharacter, trimCellValues,
                   commentMarker, overrideParsingLocale
```

### 2.2 Datetime: regex/шаблоны, зоны, локаль

Ключевое отличие от `strftime`/`chrono`-шаблона: **binjr парсит время regex-ом с именованными capture-группами**, а не format-строкой.

Механика (`ParsingProfile`):

1. Пользователь задаёт **шаблон строки** `lineTemplateExpression`, где `$YEAR`, `$MONTH`… — заполнители (`GROUP_TAG_PATTERN = \\$[a-zA-Z0-9]{2,}`).
2. `buildParsingRegexString()` заменяет каждый заполнитель на `(?<NAME>regex)` из `captureGroups`, компилирует `Pattern`.
3. `parseDateTime(text, zoneId)` сопоставляет регулярное выражение со значением ячейки и для каждой временной группы заполняет соответствующее поле времени (`timestamp.with(mapping, value)`).

Перечисление временных групп (`TemporalCaptureGroup`):

- Компоненты календаря: `YEAR`, `MONTH`, `DAY`, `HOUR`, `MINUTE`, `SECOND`, `MILLI`, `NANO`, `FRACTION` (миллисекунды).
- `OFFSET` — с трансформером, понимает `Z`, `±HH`, `±HHMM`, `±HH:MM`, число секунд.
- Epoch: `EPOCHSECONDS`, `EPOCHMILLIS`, `EPOCHMICROS`, `EPOCHNANOS`.
- Elapsed (для логов): `ELAPSEDSECONDS`, `ELAPSEDMILLIS`, `ELAPSEDMICROS`, `ELAPSEDNANOS`.

Преобразователи задаются на группу: `MONTH` понимает текстовые месяцы (`jan`/`fev`/`mar`/`apr`/`avr`/`mai`/`jui`/`aou`/… — по первым трём символам, с несколькими языками). Это компактное и полезное решение для реальных датасетов.

**Зона и локаль:** `ZoneId` и `Charset` живут на `EventFormat`, не в профиле. Отсутствующие поля времени добираются из **`TemporalAnchor`** (глобальная настройка, напр. `EPOCH`); это нужно для логов (только `HH:MM:SS`), для CSV обычно избыточно.

**Встроенные CSV-профили** (`BuiltInCsvParsingProfile`): `ISO`, `EPOCH` (секунды), `EPOCH_MS`, `LINE_NUM` (`timestampColumn = -1`, т.е. индексированный X). Они задают разумные дефолты: разделитель `,`, кавычка `"`, `readColumnNames = true`, локаль `US`, `onParsingFailure = ABORT`, комментарий `#`.

### 2.3 Сопоставление колонок (Column mapping)

- **X-ось всегда время** (`timestampColumn`), по которому строится индекс. Отдельной «X-колонки» в смысле vvv (`continuous numeric X`, `X–Y`, `categorical X`) у binjr **нет** — это логи, а не произвольные таблицы.
- **Все прочие колонки = отдельные серии** (`TimeSeriesBinding` с `legend` = имя колонки, `label` = индекс колонки как строка).
- Имя серии — заголовок колонки; пустой заголовок заменяется `Column #i`.

Вывод для vvv: binjr подтверждает правильность «каждая колонка → серия», но vvv обобщает X: `timestampColumn` становится частным случаем **явного маппинга X-колонки** (`x = колонка` + `AxisKind`), а `timestampColumn == -1` — `DiscreteIndexed` (уже есть в `vvv_core::AxisKind`).

### 2.4 Сохранение профилей и повторная загрузка

Два уровня хранения:

1. **Вложенный в источник (workspace).** `CsvFileAdapter.getParams()` сериализует профиль в JSON (`GSON.toJson(CustomCsvParsingProfile.of(profile))`) и кладёт в `adapterParams`; при загрузке workspace профиль десериализуется. → Точный профиль сохраняется вместе с рабочей областью (workspace) и гарантирует воспроизводимость.
2. **Глобальное хранилище именованных профилей.** Пользовательские профили хранятся в `UserPreferences` как JSON-массив (`userLogEventsParsingProfiles`, бэкап — `java.util.prefs`), редактируются/клонируются/удаляются, импортируются/экспортируются как `.json`.

**Повторная загрузка с тем же профилем** (`Reloadable.reload` + `ReloadPolicy`):

- `ReloadPolicy`: `UNLOADED` / `INCOMPLETE` / `ALL` — что перечитывать.
- `ReloadStatus`: `OK` / `CANCELED` / `NO_RESULTS` / `ABORTED`.
- Refresh перечитывает только изменившиеся/незагруженные ряды, не пересоздавая адаптер.

---

## 3. Ошибки и валидация

### 3.1 Поведение binjr

`ParsingFailureMode` (enum):

```text
CONCAT — склеить строку с предыдущим событием (логи, многострочные записи)
IGNORE — пропустить строку и продолжить
ABORT  — прервать обработку
```

CSV поддерживает только `ABORT` и `IGNORE` (`CsvParsingProfilesController.getSupportedUnparseableBehaviors()`); `CONCAT` для CSV отключён.

Обработка в `CsvEventParser.CsvEventIterator.next()`:

- Если колонка времени за пределами записи → `UnsupportedOperationException` с номерами колонки/полей.
- Если `parseDateTime` вернул `null` (regex не смэтчился) → инкремент счётчика; при `>= MAX_TIMESTAMP_ERRORS (1000)` → прерывание («Too many time stamp parsing errors»).
- Иначе при `IGNORE` → `logger.warn` + рекурсивный переход к следующей строке; при `ABORT` → исключение.
- Сообщение содержит: значение (обрезанное до 100 симв. через `StringUtils.ellipsize`), номер колонки, номер строки (`csvRecord.getRecordNumber()`).

**Нечисловые ячейки:** `formatToDouble` при неудаче возвращает `Double.NaN` и пишет `logger.trace` — то есть **тихо**, без счётчика ошибок и без уведомления пользователя.

**Предпросмотр/тест:** в диалоге профиля есть вкладка «Test», куда вставляется образец; `doTest()` строит таблицу разобранных событий и сообщает «Found N record(s)». Изменение любого поля профиля сбрасывает тест.

### 3.2 Что берём в vvv

- **Явные режимы** `abort` (быстрый сбой / fail-fast) и `ignore` (пропуск строки) — как поля профиля/опции `open`.
- **Детерминированные ошибки с контекстом:** `line`, `column`, значение (с обрезкой), сообщение. Совпадает с уже принятым `CsvError::Parse { line, message }` в `crates/vvv-core/src/csv.rs`.
- **Ограничение числа ошибок** (лимит + агрегат «ещё N пропущено») вместо неограниченного захламления сообщениями об ошибках.
- **`dry-run`/`validate` как команда ядра** (аналог вкладки «Test»), работающая в CLI/GUI/MCP одинаково: `open <path> profile=… --dry-run` возвращает сводку «N строк разобрано, M пропущено, K ошибок, примеры первых ошибок».

### 3.3 Что меняем относительно binjr

- **Никакого тихого `NaN`.** Числовая ошибка — это ошибка, подчинённая тому же `on_error` (в `ignore` — пропуск строки/точки и счёт, в `abort` — ошибка), а не молчаливое значение. Причина: vvv — инструмент проверки правил на истории; скрытая подмена данных недопустима.
- **`CONCAT` не берём** (лог-специфика, не нужен для CSV/таблиц).

---

## 4. Workspace / session

### 4.1 Модель binjr

`Workspace` — корневой JAXB-XML документ (`@XmlRootElement(name="Workspace")`), поля:

```text
sources         — список Source (данные/адаптеры)
worksheets      — список Worksheet (вкладки с графиками/таблицами)
dividerPosition — положение сплиттера (layout)
schemaVersion   — "3.3" (версия формата)
producerInfo    — версия приложения
```

Плюс **неперсистируемое** (`@XmlTransient`): `presentationMode`, `sourcePaneVisible`, `closedWorksheetQueue` (очередь недавно закрытых вкладок), `BindingManager`.

**`Source`** — это источник: `name`, `adapterClassName` (тип адаптера, напр. `CsvFileAdapter`), `adapterParams` (Map<String,String>, где профиль CSV лежит JSON-строкой), `adapterId` (UUID). Адаптер восстанавливается фабрикой по `adapterClassName` + `adapterParams`.

**`Worksheet`** (вкладка) содержит `Chart` (или таблицу/текст). `Chart` сохраняет:

```text
series      — List<TimeSeriesInfo> (серии на графике)
name, unit, unitPrefixes
chartType   — STACKED/AREA/LINE/SCATTER/IMPULSE/EVENT/DURATION
graphOpacity, showAreaOutline, strokeWidth
autoScaleYAxis, alwaysIncludeOriginInAutoScale, yAxisMinValue, yAxisMaxValue
timelineDisplayMode, durationUnit
```

**Миграция:** при загрузке `sanityCheck` читает `schemaVersion`; старая схема прогоняется через XSLT (`migrate_workspace_schema.xsl`); мажорная несовместимость — ошибка, минорная — предупреждение.

### 4.2 Что берём в vvv

- **Двухуровневая модель: `sources` (данные + профиль) отдельно от `views` (график + выбор серий + представление).** Это напрямую отображается на `docs/session-model.ru.md` (Session → Panels → Tabs → Chart/Table view → datasets/series/annotations) и на `docs/spec.md`.
- **`schema_version` + tolerant-чтение + явные дефолты** для отсутствующих полей (вместо XSLT — версионированный JSON).
- **Вложение профиля в описание источника** для воспроизводимости: при открытии сессии датасет парсится тем же профилем, что при сохранении.
- **Серию описывает маленький объект** `{ name, selected, color, binding }` — переносим в vvv как «серия на графике» (`TimeSeriesInfo` → будущий `vvv-core` тип серии-на-графике).

### 4.3 Что не берём

- **XML/JAXB + XSLT** — заменяем версионированным JSON (согласовано в `docs/session-model.ru.md`: `*.vvv.json` для agent/MCP-first).
- **`adapterClassName`/рефлексия/ServiceLoader** — в vvv источник описывается дискриминированным типом (`source.kind = "csv"`), а не именем Java-класса.
- **`java.util.prefs`** как хранилище — vvv использует файлы.

---

## 5. Датасеты на графике: организация и выбор видимости

### 5.1 Что реально есть в коде/UX binjr

- **Дерево источников** (`MainViewController.buildTreeViewForTarget`): `TreeView<SourceBinding>`, корень — источник, листья/ветви — серии. Иерархия задаётся строкой `treeHierarchy` = `parent + "/" + legend`; для CSV это `файл → колонки`.
- **Добавление на график — drag-and-drop** узла дерева на вкладку-график (`handleDragDroppedOnWorksheetArea`, `treeItemsAsChartList`, `addToNewWorksheet`). Серии группируются в `Chart` через `BindingsHierarchy`.
- **Фильтрация дерева** — `FilterableTreeItem` + поле поиска (regex/регистр).
- **Видимость серии** — флаг `TimeSeriesInfo.selected` (bool), управляется в панели свойств графика (`ChartPropertiesController`); цвет — `displayColor`, по умолчанию детерминированно из палитры по имени (`ColorPalette.matchEntryToLabel`).
- **Имя серии** — `displayName` (по умолчанию `legend` = заголовок колонки).

### 5.2 Что переносимо в vvv (CLI/GUI/MCP с единым ядром)

1. **Стабильный адрес серии** вместо JavaFX-узла: `sourceId + path + column` (у binjr `adapterId` + `path` + `label`). Это делает «какие серии на графике» выразимым командой, а не только мышью.
2. **Операции выбора/видимости как команды ядра**, а не жесты UI: `add-series`, `hide-series`, `show-series`, `series color=…` — GUI рисует чекбоксы/легенду поверх них, MCP/CLI вызывают то же самое. Drag-and-drop остаётся _транспортом_ GUI над этой операцией, а не бизнес-логикой.
3. **`selected` + `displayColor` + `displayName`** как минимальный контракт серии-на-графике — прямо переносится в задачу 2.3/2.5 (множественные Y, индивидуальное представление каждой серии / per-series presentation).
4. **Детерминированный цвет по имени из палитры** — переносим (цвет по умолчанию стабилен между перезапусками и не зависит от порядка добавления).
5. **Дерево «источник → серии»** переносим как _данные_ (упорядоченный список источников и их серий), а не как JavaFX `TreeView`; визуализация — egui-панель, упорядочивание/группировка — поле в сессии.

### 5.3 Что не переносим

- **JavaFX `TreeView`/`FilterableTreeItem`/drag-and-drop/Clipboard MIME** — чистый транспорт UI, заменяется egui + командами ядра.
- **`treeHierarchy` как сконкатенированная строка `parent/child`** — в vvv используем структурированную вложенность (источник → серия), без парсинга строк.

---

## 6. Отклонённые идеи

| Идея binjr                                    | Почему не берём                                                                                  |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| Lucene-индекс под CSV (`IndexBackedFileAdapter`, `DoubleDocValuesField`) | Несовместимо с «серия в оперативной памяти + LOD»; лишняя зависимость и сложность. vvv кэширует колонками позже (2.9), не через полнотекстовый индекс. |
| Regex-шаблон как единственный способ datetime | Для структурированных CSV явный template (`chrono`/`strftime`) проще и безопаснее; regex оставляем опциональным резервным вариантом (fallback) (требование spec: «templates/regex»). |
| `ParsingFailureMode.CONCAT`                   | Склейка многострочных логов; бессмысленна для CSV/таблиц.                                        |
| Тихий `NaN` для нечисловых ячеек              | Скрывает порчу данных; vvv — инструмент проверки на истории, ошибки должны быть видны.           |
| `java.util.prefs` (реестр ОС) как хранилище профилей | Не переносимо, не воспроизводимо, плохо для agent/MCP; vvv использует файлы.              |
| XSLT-миграция схемы workspace (JAXB)          | Java-специфика; vvv — версионированный JSON с явными дефолтами.                                  |
| `adapterClassName` + ServiceLoader/рефлексия  | vvv описывает источник дискриминированным типом (`kind: csv`), без имён классов.                 |
| JavaFX-диалоги/`TreeView`/drag-and-drop       | Транспорт UI; vvv — egui + единое командное ядро.                                                |
| `TemporalAnchor` для заполнения недостающих полей даты | Нужен логам (только `HH:MM:SS`); для CSV/таблиц избыточен — откладываем до реальной потребности. |
| `timestampColumn == -1` как «синтезировать время из номера строки» | В vvv это уже `AxisKind::DiscreteIndexed`; отдельного механизма не нужно.   |

---

## 7. Решения для vvv-core

### 7.1 Как определять и сохранять профиль парсинга (parsing profile)

- **Профиль = именованный сериализуемый объект** `ParsingProfile` в `vvv-core` с полями из §8. `name` + `id` (UUID) + `schema_version`.
- **Detection (частичное автоопределение / partial auto-detect) отдельно от явного профиля:** Stage 1 уже делает грубое автоопределение (разделитель `,`/`;`/whitespace, заголовок, ISO timestamp). Профиль **уточняет/переопределяет** автоопределение, а не заменяет его целиком; пользователь может явно зафиксировать каждое поле.
- **Сохранение долговременного состояния (персистенция) — два уровня (как у binjr, но файлами):**
  1. **Вложенный в сессию**: описание источника в сессии (`*.vvv.json`) хранит полный профиль → воспроизводимость «та же сессия = тот же парсинг».
  2. **Именованное хранилище профилей** (каталог/файл, напр. `profiles/*.json` или один `profiles.json`): переиспользование через `open <path> profile=<name>`.
- **Канонический `key=value`:** каждое поле профиля — опция команды `open` (`delimiter=`, `header=`, `x=`, `y=`, `datetime-format=`, `zone=`, `on-error=`, …). Профиль-файл — это те же ключи в структурированном виде; CLI/GUI/MCP не расходятся. Совместимо с §2 `docs/commands.md` и Stage 1 (без новых позиционных форм, без нарушения работы скриптов).
- **`open` без профиля** оставляет поведение Stage 1 (автоопределение); профиль — опциональное уточнение, как и требует spec («partial format auto-detection»).

### 7.2 Как сообщать о некорректных строках (malformed rows)

- **Ошибка несёт `line`, `column`, значение (обрезка), сообщение** — расширяем существующий `CsvError::Parse`.
- **Режимы** `on-error=abort` (быстрый сбой / fail-fast, по умолчанию для headless/скриптов) и `on-error=ignore` (пропуск строки).
- **Ограничение числа ошибок** + итоговая сводка: `parsed N rows, skipped M rows (K errors), first errors: …`. Первые K примеров — полные, остальные — счётчик.
- **Числовые ошибки — видимы** (не тихий `NaN`); подчиняются тому же `on-error`.
- **`validate`/`--dry-run`** — та же сводка без мутации состояния, для CLI/GUI/MCP.

### 7.3 Какие поведения binjr сознательно не копируем

- Lucene-индекс, `CONCAT`, тихий `NaN`, `java.util.prefs`, XSLT/JAXB, рефлексия по имени класса, JavaFX-виджеты, `TemporalAnchor`, regex-как-единственный-datetime. (Детали — §6.)

### 7.4 Что переносим из UX выбора датасетов

- Стабильный адрес серии (`source + path + column`); операции `add/hide/show/color` как команды ядра; контракт серии `{ name, selected, color, binding }`; детерминированный цвет по имени; дерево «источник → серии» как данные сессии.

---

## 8. Черновик schema parsing profile

JSON (первичный, согласован с выбором `*.vvv.json` в `docs/session-model.ru.md`; TOML — только если ручная правка станет основным сценарием). Поля без реализации; имена — кандидаты для опций `open` и полей `vvv-core`.

```json
{
  "schema_version": 1,
  "name": "btc-daily",
  "id": "d7f2b1c0-…",

  "format": {
    "delimiter": ",",
    "quote": "\"",
    "comment": "#",
    "trim": true,
    "header": true
  },

  "datetime": {
    "column": "date",
    "format": "%Y-%m-%d %H:%M:%S",
    "regex": null,
    "zone": "UTC",
    "epoch": null
  },

  "x": { "column": "date", "kind": "continuous-datetime" },
  "y": ["open", "high", "low", "close"],
  "exclude": ["unused"],

  "number_locale": null,
  "on_error": "abort"
}
```

Пояснения:

- `format.*` — 1:1 с `CsvParsingProfile` binjr (`delimiter`, `quoteCharacter`, `commentMarker`, `trimCellValues`, `readColumnNames`).
- `datetime.*` — обобщение `timestampColumn` + regex-подхода binjr:
  - `column` — имя или индекс колонки времени; `null` ⇒ `DiscreteIndexed` X (аналог `timestampColumn == -1`).
  - `format` — явный шаблон (предпочтительно); `regex` + необязательные именованные группы (в духе `TemporalCaptureGroup`) — опциональный резервный вариант (fallback) для «грязных» значений.
  - `zone` — `"UTC"` | `"local"` | IANA; `epoch` — `"seconds"` | `"millis"` | `null`.
- `x.kind` — значение из `vvv_core::AxisKind::as_str()` (`continuous-numeric`, `continuous-datetime`, `discrete-indexed`, `xy`, `categorical`).
- `y` — список колонок-серий (задача 2.3); каждая серия наследует `{ name, selected, color }` уже на уровне графика, не профиля.
- `number_locale` — BCP-47 (`"en-US"`, `"ru-RU"`…) для десятичного разделителя; `null` ⇒ точка (`Double::parseDouble`).
- `on_error` — `"abort"` | `"ignore"` (без `concat`).

Опции `open` (для единого `key=value`):

```text
open data.csv delimiter=; header=false comment=# trim=true \
     datetime-column=date datetime-format="%Y-%m-%d %H:%M:%S" zone=UTC \
     x=date x-kind=continuous-datetime y=open,high,low,close \
     number-locale=ru-RU on-error=abort
```

`open data.csv profile=btc-daily` применяет сохранённый профиль целиком; CLI/GUI/MCP разбирают одни и те же ключи.

---

## Acceptance checklist

- [x] **Как vvv будет определять и сохранять профиль парсинга (parsing profile)** — §7.1: профиль как именованный объект `vvv-core`; автоопределение Stage 1 уточняется профилем; два уровня сохранения (вложенный в сессию + именованное хранилище), файл JSON, те же ключи в `open` (`key=value`).
- [x] **Как сообщать о некорректных строках (malformed rows)** — §7.2: `line`/`column`/значение, режимы `abort`/`ignore`, лимит ошибок + сводка `parsed/skipped/errors`, числовые ошибки видимы, `validate`/`--dry-run`.
- [x] **Какие поведения binjr сознательно не копируем** — §6 и §7.3.
- [x] **Что переносим из UX выбора датасетов** — §5.2 и §7.4: адрес серии, команды `add/hide/show/color`, контракт `{name, selected, color, binding}`, детерминированный цвет, дерево как данные.

Рабочий код (production-code) не добавлялся; результат — этот документ.
