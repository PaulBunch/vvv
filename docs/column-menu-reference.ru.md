# Меню видимости колонок: метрики Zed

Референс — дропдаун «Change Model» (`LanguageModelSelector`) из `zed-main/`, тема **Gruvbox Dark**. Значения сняты из исходников, а не по памяти; формат ссылок — `файл:строка`. Здесь только метрики и допущения: решения vvv описаны в колонке «Адаптация vvv».

## Поверхность меню

| Метрика          | Zed                                                                               | Источник                                                                                    | Адаптация vvv                                                                   |
| ---------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| Фон              | `elevated_surface.background`: dark `#3a3735`, light `#ecddb4`                    | `crates/ui/src/styles/elevation.rs:83-91`, `assets/themes/gruvbox/gruvbox.json:17`, `:1283` | `GRUVBOX_DARK.raised` (`#3a3735`), как сейчас                                   |
| Бордер           | `1 px`, `border.variant`: dark `#494340`, light `#ddcca7`, со всех четырёх сторон | `crates/ui/src/traits/styled_ext.rs:6-12`, `assets/themes/gruvbox/gruvbox.json:12`, `:1278` | `1 px` `GRUVBOX_DARK.border_subtle` (`#494340`)                                 |
| Радиус           | `rounded_lg` = `8 px`                                                             | `crates/gpui_macros/src/styles.rs:1250-1254`, `crates/ui/src/traits/styled_ext.rs:8`        | `8 px` только для этой плавающей поверхности (исключение из `docs/ui-style.md`) |
| Слои поверхности | `elevation_3` → `ModalSurface` для picker-попапа                                  | `crates/picker/src/render.rs:72-74`, `crates/ui/src/traits/styled_ext.rs:82-84`             | собственная `Frame` вместо глобально отключённых теней/радиусов                 |

## Тень

Zed складывает несколько `BoxShadow`; смещение только по Y, spread не задаётся.

| Поверхность       | Слои (offset x/y, blur, alpha)                                                                              | Light                                                  | Источник                                  |
| ----------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ | ----------------------------------------- |
| `ElevatedSurface` | `(0, 2) blur 3 alpha .12`; `(0, 1) blur 0 alpha .06`                                                        | второй слой `alpha .03`                                | `crates/ui/src/styles/elevation.rs:49-56` |
| `ModalSurface`    | `(0, 2) blur 3 alpha .12`; `(0, 3) blur 6 alpha .08`; `(0, 6) blur 12 alpha .04`; `(0, 1) blur 0 alpha .12` | слои 1–2 и 4: `alpha .06`, `.06`, `.04` соответственно | `crates/ui/src/styles/elevation.rs:58-77` |

- Цвет всех слоёв — чёрный (`hsla(0, 0, 0, alpha)`), spread `0`, inset нет; тень читается как мягкое затемнение снизу и по краям.
- Pickers/попапы используют `ModalSurface` (4 слоя), а не `ElevatedSurface` (2 слоя): `crates/picker/src/render.rs:72-74`.
- **Допущение vvv:** `egui::epaint::Shadow` поддерживает один слой. В реализации используется одна аппроксимация `offset (0, 4)`, `blur 12`, `alpha 56/255` вместо четырёх слоёв; при необходимости точного совпадения позже можно рисовать слои вручную.

## Ширина, высота, переполнение

| Метрика      | Zed                                                                                              | Источник                                                                 | Адаптация vvv                                               |
| ------------ | ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------ | ----------------------------------------------------------- |
| Ширина       | фиксированная `34 rem` = `544 px` при rem `16 px`                                                | `crates/picker/src/picker.rs:45`, `crates/picker/src/shape.rs:204-214`   | контент `200 px` + по `1 px` бордера = `202 px`             |
| Высота       | до `24 rem` = `384 px`, сжимается под контент                                                    | `crates/picker/src/picker.rs:46`, `crates/picker/src/shape.rs:204-214`   | высота по контенту; список ограничен `320 px`               |
| Переполнение | список получает `max_h`, `overflow_hidden` и кастомный вертикальный скроллбар; футер вне скролла | `crates/picker/src/render.rs:220-253`, `crates/picker/src/render.rs:269` | `ScrollArea::vertical().max_height(320)`, футер вне скролла |

## Позиционирование

| Метрика            | Zed                                                                                                | Источник                                                                                                           | Адаптация vvv                                        |
| ------------------ | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------- |
| Anchor             | `TopRight` у триггера                                                                              | `crates/language_model_selector/src/language_model_selector.rs:641-664`                                            | `RectAlign::BOTTOM_END`                              |
| Attach             | при отсутствии места переворачивается на противоположную сторону (`TopRight` → `BottomRight`)      | `crates/ui/src/components/popover_menu.rs:227-231`, `:246-258`                                                     | `egui::Popup` сам переворачивает и удерживает в окне |
| Зазор от триггера  | `(0, 2) px` у «Change Model»; у `PickerPopoverMenu` по умолчанию `(0, -2)`, затем переопределяется | `crates/language_model_selector/src/language_model_selector.rs:666-669`, `crates/picker/src/popover_menu.rs:48-52` | `gap(2.0)`                                           |
| Зазор по умолчанию | `5 px` = `4 px` паддинга + `1 px` бордера, если offset не задан                                    | `crates/ui/src/components/popover_menu.rs:260-272`                                                                 | не используется: задан явный `2 px`                  |
| Границы окна       | попап клипается/сдвигается в пределах viewport                                                     | `crates/ui/src/components/popover_menu.rs:229-232`, `crates/picker/src/shape.rs:404-419`                           | `egui::Popup` удерживает в пределах окна             |

## Типографика

| Метрика                     | Zed                                                                           | Источник                                                                                                            | Адаптация vvv                                                               |
| --------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| Семейство                   | UI-шрифт из настроек (не фиксирован темой)                                    | `crates/ui/src/styles/typography.rs:20-26`                                                                          | Lilex Monospace (`theme::ui_font()`)                                        |
| Строка списка               | `LabelSize::Default` = `14 px`                                                | `crates/ui/src/components/label/label_like.rs:242-247`, `crates/ui/src/styles/typography.rs:44-53`                  | `13 px` (`TEXT_UI`), как весь shell                                         |
| Заголовок секции            | `LabelSize::XSmall` = `10 px`, `Color::Muted`                                 | `crates/language_model_selector/src/model_selector_components.rs:28-41`, `crates/ui/src/styles/typography.rs:66-75` | секции `Columns` и `Rows`: `10 px` `text_muted`, слева `10 px`              |
| Основной текст              | `text` = `#fbf1c7` (dark) / `#282828` (light)                                 | `assets/themes/gruvbox/gruvbox.json:31`, `:1296`                                                                    | `GRUVBOX_DARK.text_primary`                                                 |
| Приглушённый текст          | `text.muted` = `#c5b597` (dark) / `#5f5650` (light)                           | `assets/themes/gruvbox/gruvbox.json:32`, `:1298`                                                                    | `GRUVBOX_DARK.text_muted`                                                   |
| Акцент                      | `text.accent` = `#83a598` (dark) / `#0b6678` (light)                          | `assets/themes/gruvbox/gruvbox.json:35`, `:1301`                                                                    | `GRUVBOX_DARK.focus`                                                        |
| Заголовок секции, геометрия | `px 8`, `pb 4`, при бордере ещё `mt 4`, `pt 8`, `border_t_1` `border.variant` | `crates/language_model_selector/src/model_selector_components.rs:28-41`                                             | строка текста, `8 px` сверху и снизу; верхний бордер `1 px` `border_subtle` |

## Строки списка

| Метрика                | Zed                                                                                             | Источник                                                                                                                          | Адаптация vvv                                                              |
| ---------------------- | ----------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| Высота                 | `Sparse`: `py_1` = `4 px` сверху/снизу + строка текста; фактически ≈ `28 px`                    | `crates/ui/src/components/list/list_item.rs:360-369`, `crates/ui/src/styles/spacing.rs:29-44`                                     | `24 px` на строку                                                          |
| Вертикальные отступы   | `py_1` = `4 px`                                                                                 | `crates/ui/src/components/list/list_item.rs:365-369`                                                                              | строка целиком `24 px`                                                     |
| Padding списка         | явно не задан у picker; общий `List` component использует `py Base04` = `4 px`                  | `crates/picker/src/render.rs:220-253`, `crates/ui/src/components/list/list.rs:78-83`                                              | сверху задаёт `8 px` заголовка секции; `6 px` снизу внутри scroll-контента |
| Горизонтальные отступы | inset: внешний `px Base04` = `4 px` + внутренний `px Base06` = `6 px`, итого `10 px` на сторону | `crates/ui/src/components/list/list_item.rs:306-310`, `:360-369`, `crates/ui/src/styles/spacing.rs:29-44`                         | текст `10 px` от края меню (`4 + 6`)                                       |
| Gap                    | `gap_1` = `4 px` между start-slot и label; в `end_slot` — `gap_1p5` = `6 px`                    | `crates/ui/src/components/list/list_item.rs:363`, `crates/language_model_selector/src/model_selector_components.rs:178-184`       | `6 px` между усечённым именем и галочкой                                   |
| Hover-фон              | `ghost_element.hover`: dark `#494340`, light `#ddcca7`                                          | `crates/ui/src/components/list/list_item.rs:379-385`, `assets/themes/gruvbox/gruvbox.json:27`, `:1293`                            | `GRUVBOX_DARK.border_subtle` (`#494340`)                                   |
| Inset / радиус         | inset-строки: внешний сдвиг `4 px` и `rounded_sm` = `4 px`                                      | `crates/ui/src/components/list/list_item.rs:404-410`, `crates/gpui_macros/src/styles.rs:1245-1249`                                | hover-плашка inset `4 px`, радиус `2 px` (проектный `ACCENT_RADIUS`)       |
| Усечение имени         | `Label::truncate()` → `…` по доступной ширине                                                   | `crates/language_model_selector/src/model_selector_components.rs:160-164`, `crates/ui/src/components/label/label_like.rs:262-267` | усечение с `…` до слота галочки                                            |

## Правая галочка

| Метрика        | Zed                                                                                | Источник                                                                                                                        | Адаптация vvv                                                |
| -------------- | ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| Иконка         | `IconName::Check`                                                                  | `crates/language_model_selector/src/model_selector_components.rs:178-184`                                                       | Lucide `check` через `Painter`                               |
| Размер         | `IconSize::Small` = `14 px`                                                        | `crates/ui/src/components/icon.rs:58-80`                                                                                        | `14 px`                                                      |
| Цвет           | `Color::Accent` = `text.accent` (`#83a598` dark)                                   | `crates/language_model_selector/src/model_selector_components.rs:183`, `assets/themes/gruvbox/gruvbox.json:35`                  | `GRUVBOX_DARK.focus`                                         |
| Отступы / слот | правый `pr_2` = `8 px`, gap `1p5` = `6 px`; слот прижат вправо (`justify_between`) | `crates/language_model_selector/src/model_selector_components.rs:178-184`, `crates/ui/src/components/list/list_item.rs:440-443` | `12 px` от края меню (`4 px` inset + `8 px`), `6 px` воздуха |
| Когда видна    | только у выбранного элемента (`when(self.is_selected)`)                            | `crates/language_model_selector/src/model_selector_components.rs:182-184`                                                       | только у видимых колонок                                     |
| Геометрия SVG  | путь `M4.625 8.98121 L7.03402 10.7714 L11.3437 4.75989`, stroke `1.2`, round caps  | `assets/icons/check.svg:1-3`                                                                                                    | та же геометрия в `crates/vvv-ui/src/icons.rs`               |

## Разделитель и футер

| Метрика                       | Zed                                                                     | Источник                                                                                                           | Адаптация vvv                                     |
| ----------------------------- | ----------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------- |
| Разделитель                   | верхний бордер футера `1 px` `border.variant`, от края до края контента | `crates/language_model_selector/src/model_selector_components.rs:233-237`, `assets/themes/gruvbox/gruvbox.json:12` | `1 px` `border_subtle` на всю ширину `200 px`     |
| Padding футера                | `p_1p5` = `6 px` со всех сторон                                         | `crates/language_model_selector/src/model_selector_components.rs:233-237`                                          | `6 px`                                            |
| Кнопка                        | full-width, `ButtonStyle::Outlined`                                     | `crates/language_model_selector/src/model_selector_components.rs:238-242`                                          | full-width outlined `Show all`                    |
| Высота кнопки                 | `ButtonSize::Default` = `22 px`                                         | `crates/ui/src/components/button/button_like.rs:454-470`                                                           | `22 px`                                           |
| Горизонтальный padding кнопки | `Base04` = `4 px`                                                       | `crates/ui/src/components/button/button_like.rs:815-821`                                                           | не нужен: текст центрируется по full-width кнопке |
| Радиус кнопки                 | `rounded_sm` = `4 px`                                                   | `crates/ui/src/components/button/button_like.rs:809-813`, `crates/gpui_macros/src/styles.rs:1245-1249`             | `2 px` (`ACCENT_RADIUS`)                          |
| Бордер кнопки                 | `border.variant`                                                        | `crates/ui/src/components/button/button_like.rs:223-228`                                                           | `border_subtle`                                   |
| Hover кнопки                  | `ghost_element.hover`                                                   | `crates/ui/src/components/button/button_like.rs:279-285`                                                           | `border_subtle`                                   |

## Допущения и отличия

- Фактическая высота строки зависит от метрик шрифта и line-height; в Zed она не задана числом. Оценка `≈ 28 px` — расчёт по `14 px` строке и `py_1`, а не измерение рендера.
- Семейство UI-шрифта в Zed задаётся настройками пользователя, поэтому в таблице не фиксируется конкретное имя.
- `egui` рисует один слой тени, поэтому четырёхслойная `ModalSurface` аппроксимируется одним `Shadow` (см. раздел «Тень»).
- В vvv контент меню уже (`200 px`), чем picker Zed (`544 px`); поэтому максимальная высота списка `320 px` вместо `384 px`.
- Вертикальный padding списка (`6 px`) — выбор vvv для «воздуха»: в picker Zed он явно не задан, а общий `List` component использует `4 px`. Padding живёт внутри scroll-контента и уезжает вместе со строками.
- Hover-плашка строки отступает от боковых краёв на `4 px`, как внешний inset Zed; текст остаётся на `10 px` от края меню, поэтому inset не увеличивает расстояние до имени.
- Радиус `8 px` и `1 px` бордер `border.variant` — осознанное исключение для этой плавающей поверхности; глобальные правила `docs/ui-style.md` (квадратные панели, без теней) для остального shell не меняются.
