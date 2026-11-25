# Существующие инструменты и библиотеки

Список кандидатов для визуализации и исследования больших наборов числовых данных.  
Сгруппирован по типу. Ссылки и краткие пояснения — для последующего изучения и тестирования.

Приоритет при оценке — производительность, низкое потребление ресурсов, возможность расширения (в т.ч. MCP), поддержка больших объёмов данных и разметки.

## 1. Наиболее релевантные кандидаты (Rust / high-performance)

Эти решения лучше всего соответствуют исходным требованиям по производительности, минимальному потреблению ресурсов и предпочтению Rust / лёгкого стека.

### FerroChart

- Репозиторий: [github.com/0x0077/ferrochart](https://github.com/0x0077/ferrochart)
- Сайт: [ferrochart.com](https://ferrochart.com/)
- Crates: `ferrochart-*` (core, plot, indicators, orderflow, render-wgpu, render-cpu и др.)
- Стек: Pure Rust, wgpu / tiny-skia, native + WASM
- Лицензия: Apache-2.0
- Что закрывает: очень высокая производительность (1M баров в браузере ~40–300 мс, 10M native), LOD, свечи, индикаторы, order-flow, drawing tools, синхронизация панелей
- Ограничения: молодой проект (2026), API ещё развивается; overlay скриншота нужно проверять/добавлять
- Оценка как основы: **сильный кандидат**. Максимально соответствует требованиям по производительности.

### egui-charts

- Репозиторий: [github.com/userFRM/egui-charts](https://github.com/userFRM/egui-charts)
- Стек: egui + eframe (immediate mode)
- Лицензия: MIT OR Apache-2.0
- Что закрывает: свечи + много типов графиков, ~95 drawing tools, 130+ индикаторов, multi-chart layouts, replay, order-flow (footprint, volume profile), сохранение разметки
- Ограничения: привязан к egui (лёгкий, но не самый минимальный); idle-repaint на web; большой функционал может быть избыточен
- Оценка как основы: **отличная основа** для desktop-инструмента. Легко встроить разметку и статистику.

### feather-charts

- Репозиторий: [github.com/nimanoori22/feather-charts](https://github.com/nimanoori22/feather-charts)
- Стек: Iced 0.14 + TinySkia / wgpu
- Лицензия: Apache-2.0
- Что закрывает: порт Lightweight Charts — свечи, volume, синхронизированные панели, pan/zoom, image watermarks, screenshot export
- Ограничения: ещё in-progress, меньше drawing tools, меньше community
- Оценка как основы: **хороший прототип**. Image watermark уже есть — близко к идее верификации данных скриншотом.

### charting

- Репозиторий: [github.com/ChloePike/charting](https://github.com/ChloePike/charting)
- Crate: [charting](https://crates.io/crates/charting)
- Стек: egui
- Лицензия: GPL-3.0-only
- Что закрывает: свечи в стиле TradingView, overlay API, drawing tools, order-flow layers
- Ограничения: GPL-3.0, извлечён из торгового терминала
- Оценка: можно использовать как референс/код-базу, но лицензия ограничивает.

## 2. Специализированные библиотеки финансовых графиков (JS / Web)

### TradingView Lightweight Charts

- Репозиторий: [tradingview/lightweight-charts](https://github.com/tradingview/lightweight-charts)
- Документация: [tradingview.github.io/lightweight-charts](https://tradingview.github.io/lightweight-charts/)
- Лицензия: Apache-2.0
- Кратко: Высокопроизводительные canvas-графики специально для финансовых данных. Минимальный размер, отличная работа с большими объёмами свечей. Нет встроенных индикаторов и инструментов рисования — всё добавляется самостоятельно.

### KLineChart

- Репозиторий: [klinecharts/KLineChart](https://github.com/klinecharts/KLineChart)
- Лицензия: Apache-2.0
- Кратко: Лёгкая canvas-библиотека с нулевыми зависимостями. Встроенные технические индикаторы и инструменты рисования.

### TradeCanvas

- Сайт / npm: [@tradecanvas/chart](https://www.npmjs.com/package/@tradecanvas/chart)
- Лицензия: MIT
- Кратко: Полноценный charting engine (свечи, Renko, индикаторы, drawing tools, live data). Более тяжёлый, чем Lightweight Charts.

### Другие JS-варианты (для справки)

- **uPlot** — очень быстрый, минималистичный.
- **Apache ECharts** — мощный, но более общий (есть candlestick).

## 3. Python-экосистема

Python рассматривается только как возможный скриптовый слой внутри инструмента (не как предпочтение по UI).

### Plotly + Dash / Streamlit

- Plotly: [plotly.com](https://plotly.com/python/)
- Streamlit: [streamlit.io](https://streamlit.io/)
- Кратко: Интерактивные графики + быстрая сборка дашбордов. Plotly хорошо умеет candlestick и финансовые layout’ы. Подходит для статистики и исследовательских панелей.

### mplfinance / Matplotlib

- [matplotlib/mplfinance](https://github.com/matplotlib/mplfinance)
- Кратко: Классика для статических и полуинтерактивных финансовых графиков в Jupyter. Хорош для отчётов и быстрых проверок.

### vectorbt

- [polakowo/vectorbt](https://github.com/polakowo/vectorbt)
- Кратко: Векторизованный бэктестинг + визуализация результатов (equity, trades, heatmaps). Быстрый перебор параметров. Полезен, если позже понадобится массовое тестирование идей. Полезен при массовом тестировании идей.

### Backtrader

- [mementum/backtrader](https://github.com/mementum/backtrader)
- Кратко: Event-driven бэктестер с встроенным plotting. Удобен для классического тестирования правил. Разработка замедлилась, но экосистема большая.

### finplot

- [highfestiva/finplot](https://github.com/highfestiva/finplot)
- Кратко: Быстрые финансовые графики на PyQt. Удобен для десктопного исследования больших рядов.

## 4. Готовые open-source приложения / платформы

### binjr

- Сайт: [binjr.eu](https://binjr.eu)
- Репозиторий: [github.com/binjr/binjr](https://github.com/binjr/binjr)
- Стек: Java / JavaFX
- Лицензия: **Apache-2.0**
- Кратко: Standalone time series browser. Локальный клиент без серверной БД. Отлично работает с большими CSV, RRD, логами и другими временными рядами. Drag & drop композиция видов, zoom, история навигации (back/forward), синхронизация вкладок, сохранение сессий. Низкий порог входа по сравнению с Grafana. Поддерживает numeric charts и текстовые log-визуализации. Специализированных свечных/OHLC-графиков для финансовых данных нет (и не появлялось).
- **Важная фишка**: настраиваемые CSV Parsing Profiles с regex/capture-group шаблонами для даты-времени (можно нормализовать нестандартные форматы timestamp). Профили сохраняются, импортируются/экспортируются. UX редактора шаблонов неудобный, но сама возможность — полезная. Имеет смысл позаимствовать идею и значительно улучшить (частичная автодетекция, более понятный UI, превью).
- Оценка: **полезный прототип** для навигации по большим временным рядам и локальной работы с CSV. Многие UX-идеи (drag & drop, session files, synchronized views, history, flexible CSV parsing) стоит позаимствовать. Не закрывает financial-specific требования (свечи, разметка паттернов, order-flow).

### OpenBB

- [OpenBB-finance/OpenBB](https://github.com/OpenBB-finance/OpenBB)
- Кратко: Open-source инвестиционная research-платформа. Более широкий охват, чем нужно.

### TickView

- [svopex/TickView](https://svopex.github.io/TickView/en/)
- [github.com/svopex/TickView](https://github.com/svopex/TickView)
- Кратко: Локальный open-source аналог TradingView. Свечи, индикаторы, drawings, multi-chart.

### OpenChart

- [longsurf-ai/openchart](https://github.com/longsurf-ai/openchart)
- Кратко: OSS trading workspace с акцентом на AI-агентов.

### Другие упоминания

- **Freqtrade** — в основном crypto-бот.
- **NautilusTrader**, **LEAN (QuantConnect)** — тяжёлые движки; избыточны для текущего этапа.
- Китайские стеки (vnpy, QUANTAXIS, Hikyuu) — мощные, документация преимущественно на китайском.

## 5. Общие BI / Dashboard-инструменты

- **Apache Superset** / **Metabase** / **Grafana** — если данные в БД и нужны стандартные дашборды. Меньше заточены под financial time-series и ручную разметку паттернов.

## Рекомендации по приоритету изучения

1. **FerroChart** — максимальная производительность, pure Rust, LOD, drawing tools.
2. **egui-charts** — богатый функционал разметки и индикаторов, удобен для desktop.
3. **feather-charts** — близкий порт Lightweight Charts + image watermark (полезно для верификации).
4. **binjr** — прототип UX для работы с большими временными рядами и локальными CSV (навигация, сессии, drag & drop).
5. **Lightweight Charts / KLineChart** — если потребуется web-фронт.
6. Python-инструменты — только как вспомогательный слой анализа, не как основа UI.

После тестирования зафиксировать выводы (плюсы/минусы, соответствие `spec.md`, возможность MCP) в отдельном документе.
