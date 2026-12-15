// Newest first. The launcher badge and history share one version.
export const releaseHistory = [
  {
    "version": "0.1.9-rc.4",
    "date": "15.12.2026",
    "ru": {
      "title": "Управление модами",
      "status": "Пользовательские настройки сохраняются.",
      "items": [
        "На новой установке OneClick переключается цифрой 6 в верхнем ряду. На геймпаде нажми R3 + L1 или RS + LB.",
        "Для старого профиля с End сочетание геймпада остаётся прежним.",
        "В новой установке Kerosene открывается по F4 или R1 + влево. F7 остаётся за видом от первого лица."
      ]
    },
    "en": {
      "title": "Mod shortcuts",
      "status": "Existing configurations stay intact.",
      "items": [
        "New installations use the top-row 6 key for OneClick. Use R3 + L1 or RS + LB on a controller.",
        "Controller input also works with the previous End profile.",
        "New Kerosene profiles use F4 or RB + D-pad Left. F7 remains available for first-person view."
      ]
    }
  },
  {
    "version": "0.1.9-rc.3",
    "date": "15.12.2026",
    "ru": {
      "title": "Новый облик RASSOL",
      "status": "Изменения интерфейса и первого запуска. Параметры качества сохранены.",
      "items": [
        "У RASSOL теперь своя зелёная тема и навигация с пиктограммами.",
        "При первом запуске лаунчер открывается на английском. Язык можно поменять кнопками EN и RU вверху справа.",
        "Под названиями игровых модов появились короткие описания.",
        "OneClick в игре · End на клавиатуре, R3 + L1 на PlayStation или нажатие правого стика и LB на Xbox.",
        "Выбор Series S и Series X перенесён на главную рядом с разрешением.",
        "DLSS 5 OneClick включает весь графический комплект одним переключателем. При первом запуске все моды выключены."
      ]
    },
    "en": {
      "title": "A new look for RASSOL",
      "status": "Interface and first-run changes. Graphics quality settings are unchanged.",
      "items": [
        "A green default theme and a compact navigation bar with icons.",
        "New installations start in English. Use EN and RU in the title bar to switch languages.",
        "Short descriptions under each game mod explain what it does.",
        "Use End or R3 + L1 in game for OneClick. On Xbox press Right Stick and LB.",
        "Switch between Series S and Series X on the home screen beside the resolution selector.",
        "One DLSS 5 OneClick switch controls the whole graphics package. All mod switches start off."
      ]
    }
  },
  {
    "version": "0.1.9-rc.2",
    "date": "15.12.2026",
    "ru": {
      "title": "Моды и управление",
      "status": "Предварительная версия для Windows. После изменения модов запустите игру заново.",
      "items": [
        "У каждого мода есть свой переключатель. Всё выключено при первом запуске. Импорт оставляет музыку в исходной папке.",
        "ReShade и OneClick подключаются отдельно от нативных модов. Ядро перенесено в папку engine.",
        "Обновлён редактор управления с проверкой конфликтов назначений."
      ]
    },
    "en": {
      "title": "Mods and controls",
      "status": "Windows release candidate. Restart the game to apply changes to mods.",
      "items": [
        "Optional mods have individual switches and start disabled. Import leaves your music in its original folder.",
        "ReShade and OneClick have independent controls. The core now lives in the engine folder.",
        "Updated the controls editor with binding conflict checks."
      ]
    }
  },
  {
    "version": "0.1.9-rc.1",
    "date": "15.12.2026",
    "ru": {
      "title": "Проверка переносной сборки",
      "status": "Предварительная версия для Windows. Выбранные режимы графики применяются при следующем запуске игры.",
      "items": [
        "При первом запуске сохранения и настройки хранятся в папке RASSOL. Путь к игре выбирается отдельно.",
        "Для чистой установки выбран профиль Series S с автоматическим разрешением. «Ультра» включается вручную.",
        "Обычный запуск из лаунчера изолирован от параметров тестового стенда. Генерация кадров настраивается отдельно от детализации."
      ]
    },
    "en": {
      "title": "Portable build checks",
      "status": "Windows release candidate. Graphics changes apply at the next launch.",
      "items": [
        "New installations keep settings and saves in the RASSOL folder. Select the game folder separately.",
        "New profiles start with Series S and automatic resolution. Ultra is an explicit choice.",
        "Play is isolated from benchmark controls. Frame generation and graphics detail remain separate choices."
      ]
    }
  },
  {
    "version": "0.1.8",
    "date": "15.12.2026",
    "ru": {
      "title": "Четыре профиля графики",
      "status": "Настройки применяются при следующем запуске. «Ультра» сохраняет параметры эталонного ПК. Ядро игры осталось от версии 0.1.7.",
      "items": [
        "Низкие — 1080p Performance. Средние и высокие — 1440p Balanced и Quality. Ультра — 2160p Quality.",
        "Профили меняют дальность, плотность улиц, тени, освещение, деревья, частицы и воду. Генерация кадров и выбор технологии апскейлинга сохраняются.",
        "Кнопка возврата восстанавливает прежнее разрешение, режим и детализацию. При ручных изменениях появится «Свой вариант»."
      ]
    },
    "en": {
      "title": "Four graphics presets",
      "status": "Changes take effect on the next launch. Ultra matches the reference PC. The game core is unchanged from 0.1.7.",
      "items": [
        "Low uses 1080p Performance. Medium and High use 1440p Balanced and Quality. Ultra uses 2160p Quality.",
        "Presets adjust draw distance, street density, shadows, lighting, trees, particles and water. The upscaler and frame generation stay as selected.",
        "Undo restores resolution, mode and detail. Manual changes are marked as a custom mix."
      ]
    }
  },
  {
    "version": "0.1.7",
    "date": "15.12.2026",
    "ru": {
      "title": "Подгрузка города и плавность камеры",
      "status": "В машине 27,18 базовых FPS, в худшую секунду 24,23. Генерация кадров не учитывается. Цель — минимум 40 FPS.",
      "items": [
        "При загрузке заранее готовятся редкие варианты отрисовки. Это снижает риск паузы при резком повороте камеры и может увеличить время запуска.",
        "Мелкие записи в видеопамять объединяются. На процессорах от 24 потоков текстуры могут готовиться параллельно.",
        "Загрузка мира и декодирование звука реже ждут общей очереди. Для трассировки лучей добавлен резервный буфер.",
        "Пресеты и DLSS сохранены. Бенчмарк проверяет 36 поворотов камеры. Для отчёта после своей поездки запусти FrameReport.cmd."
      ]
    },
    "en": {
      "title": "City streaming and camera motion",
      "status": "The drive averaged 27.18 base FPS with 24.23 FPS in the slowest second. Generated frames are excluded. The target is at least 40 FPS.",
      "items": [
        "The loader prepares rare graphics pipelines before gameplay. This can take extra time at startup and reduces the risk of a stall during camera turns.",
        "Small GPU writes are grouped. On systems with at least 24 CPU threads, texture preparation can run in parallel.",
        "World streaming and audio decoding share fewer locks. Ray tracing can use a spare scratch buffer.",
        "Graphics presets and DLSS are unchanged. The benchmark checks 36 camera turns. For a report on your own drive, run FrameReport.cmd."
      ]
    }
  },
  {
    "version": "0.1.6",
    "date": "14.12.2026",
    "ru": {
      "title": "Бенчмарк и подгрузка ресурсов",
      "status": "В основной части последнего теста 0.1.5 получилось 24,04 FPS. Для сравнения сборок теперь есть автоматический тест. Цель — минимум 40 базовых кадров в секунду, затем 60.",
      "items": [
        "После сборки ядра тест сам загружает копию сохранения и проверяет поездку на машине, полёт над трафиком и панораму города. График и путь камеры доступны в Bench.html.",
        "Повторно используемые блоки текстур остаются в оперативной памяти. Кэш занимает до 256 МиБ и очищается при нехватке памяти. Часть загрузок идёт сразу в буфер текстуры, без промежуточного копирования.",
        "После окончания работы видеокарты часть буферов освобождается в фоне. При нехватке видеопамяти действует прежний порядок.",
        "Два эксперимента с потоками из 0.1.5 по умолчанию выключены. В контрольном запуске было меньше длинных кадров. Графика и генерация кадров сохранены.",
        "FrameReport.cmd показывает весь измеренный сеанс, тяжёлые отрезки и отдельные задержки. Ранние кадры и основная часть видны отдельно."
      ]
    },
    "en": {
      "title": "Benchmark and resource streaming",
      "status": "The main part of the last 0.1.5 test averaged 24.04 FPS. New builds now share an automated test. The target is at least 40 base FPS, then 60.",
      "items": [
        "New core builds run a drive, a low pass over traffic and a city panorama on a separate save copy. Bench.html shows frame times and the camera path.",
        "Recurring texture blocks can stay in a RAM cache of up to 256 MiB. The cache clears under memory pressure. Some reads go straight to a private texture buffer, saving one copy.",
        "After GPU completion some buffers can be released in the background. The original path stays active under video memory pressure.",
        "Both 0.1.5 CPU experiments are off by default. The control run had fewer long frames. Graphics and frame generation settings remain unchanged.",
        "FrameReport.cmd covers the full recorded session, slow intervals and individual stalls. Early frames and the main segment are shown separately."
      ]
    }
  },
  {
    "version": "0.1.5",
    "date": "14.12.2026",
    "ru": {
      "title": "Подготовка кадров в городе",
      "status": "В худшие полминуты 0.1.4 дала 23,73 FPS. В пяти кадрах от 100 мс игра долго ждала перевода графических команд. Проверяем, сократилось ли ожидание.",
      "items": [
        "На Ryzen 9 9950X3D игра остаётся на ядрах с большим кэшем. Восемь потоков перевода графических команд получают вторую группу ядер.",
        "На процессорах с 24 потоками и больше перевод начинается раньше. Тяжёлые списки могут пройти вперёд до двух раз подряд. Видеокарта получает команды в прежнем порядке.",
        "Графика и генерация кадров сохранены. После заезда FrameReport.cmd сравнит основную часть поездки, худшие полминуты и финиш. Цель — 33,33 мс на базовый кадр."
      ]
    },
    "en": {
      "title": "Preparing city frames",
      "status": "The slowest half minute of the 0.1.4 drive averaged 23.73 FPS. Five frames of at least 100 ms involved long command translation waits. A new drive will show how much this changes.",
      "items": [
        "On the Ryzen 9 9950X3D the game stays on the cores with the larger cache. Eight command translation workers use the second group of cores.",
        "On CPUs with 24 or more threads, translation can start sooner. Large jobs can move ahead twice in succession. GPU submission order is preserved.",
        "Graphics and frame generation settings are unchanged. Run FrameReport.cmd to compare the main drive, worst half minute and finish. The base frame budget is 33.33 ms."
      ]
    }
  },
  {
    "version": "0.1.4",
    "date": "14.12.2026",
    "ru": {
      "title": "Просадки в городе и видеопамять",
      "status": "В худшие 30 секунд заезда на 0.1.3 было 20,57 FPS и 24 кадра от 100 мс. Цель для 0.2 — стабильные 30 базовых FPS в городе. В худшие полминуты 0.1.4 получилось 23,73 FPS и 5 кадров от 100 мс.",
      "items": [
        "В 4K на видеокартах с объёмом памяти свыше 12 до 16 ГиБ страницы геометрии получают собственные блоки по 16 МиБ. Теперь временные буферы можно освобождать независимо.",
        "При нехватке видеопамяти ядро раньше снимает привязку пустующих страниц. Если они быстро понадобились снова, досрочная очистка приостанавливается.",
        "Настройки графики, генерации кадров и плотности города сохранены. После поездки FrameReport.cmd сравнит худшие полминуты и последние полторы минуты с 0.1.3 и контрольным заездом 0.1.2."
      ]
    },
    "en": {
      "title": "City stutter and video memory",
      "status": "The worst 30 seconds in the 0.1.3 run averaged 20.57 FPS with 24 frames lasting at least 100 ms. Our goal for 0.2 is a steady 30 base FPS in the city. The worst half minute of 0.1.4 averaged 23.73 FPS with 5 frames lasting at least 100 ms.",
      "items": [
        "At 4K on cards with more than 12 and up to 16 GiB of VRAM, geometry pages now have dedicated 16 MiB blocks. Temporary buffer blocks can be released independently.",
        "Under memory pressure the core can unmap idle pages sooner. It pauses early cleanup if those pages are needed again shortly.",
        "Graphics, frame generation and population settings are unchanged. Run FrameReport.cmd after driving to compare the worst 30 seconds and the last 90 seconds to 0.1.3 and the 0.1.2 control drive."
      ]
    }
  },
  {
    "version": "0.1.3",
    "date": "14.12.2026",
    "ru": {
      "title": "Плавность в городе",
      "status": "Цель 0.2 — стабильные 30 базовых FPS в городе. На контрольном участке 0.1.2 без фоновой отправки было в среднем 25,77 FPS. У 0.1.3 на финише 25,78 FPS, но кадров от 100 мс было 22 против 2 в контрольном заезде.",
      "items": [
        "Игра снова отправляет команды из вызывающего потока. В двух заездах 0.1.2 за последние полторы минуты было 149 длинных кадров с фоновой отправкой и 2 без неё. Нагрузка различалась.",
        "При записи команд одна блокировка теперь охватывает несколько привязок ресурсов подряд. Порядок команд сохранён.",
        "На мощных ПК при очереди срочных запросов и запасе оперативной памяти до двух дополнительных потоков готовят графические конвейеры для геометрии.",
        "Групповая загрузка текстур и настройки графики сохранены. После заезда открой FrameReport.cmd для сравнения последних полутора минут с контрольным запуском."
      ]
    },
    "en": {
      "title": "City frame pacing",
      "status": "Our goal for 0.2 is a steady 30 base FPS in the city. The 0.1.2 control drive averaged 25.77 FPS in its final segment. The final segment of 0.1.3 averaged 25.78 FPS, with 22 frames lasting at least 100 ms compared to 2 in the control run.",
      "items": [
        "The calling thread now submits commands by default. In the last 90 seconds of two different 0.1.2 runs we saw 149 long frames with background submission and 2 without it. Workloads differed.",
        "Consecutive resource bindings share a state lock and keep their original order.",
        "On suitable PCs with enough free memory, up to two extra workers can help with urgent geometry pipelines.",
        "Batched texture uploads and graphics settings are preserved. Run FrameReport.cmd after driving to compare the final 90 seconds against the control run."
      ]
    }
  },
  {
    "version": "0.1.2",
    "date": "14.12.2026",
    "ru": {
      "title": "Городская нагрузка",
      "status": "В последних 18 интервалах обычного заезда в среднем 18,37 базового FPS. В контрольном запуске без фоновой отправки — 25,77 FPS.",
      "items": [
        "В RassolCore.exe на ПК с 16 и более доступными потоками для кадра часть подготовки команд перенесена с потока игры на отдельный поток. Готовые группы отправляются на GPU по порядку.",
        "Команды, которые публикуют геометрию для трассировки лучей или требуют синхронного исполнения, по-прежнему завершаются на прежнем пути.",
        "Для независимых загрузок текстур видеокарта выполняет переходы между режимами доступа сразу для группы. При пересечении данных остаётся последовательная обработка.",
        "В сценах с большим числом объектов ядро реже запрашивает повторные ссылки на одни и те же ресурсы. Профили, разрешение, DLSS, генерация ×3 и настройки мира сохранены.",
        "В журнале сеанса теперь видны затраты на передачу команд и причины ожидания очереди. После поездки открой FrameReport.cmd в папке сборки."
      ]
    },
    "en": {
      "title": "City rendering",
      "status": "The final 18 intervals averaged 18.37 base FPS with background submission and 25.77 FPS in the control run without it.",
      "items": [
        "RassolCore.exe prepares eligible batches on a separate worker when at least 16 frame threads are available. Ready groups are submitted to the GPU in order.",
        "Synchronous callbacks and ray tracing geometry publication stay on the original path.",
        "Compatible texture uploads share GPU state transitions. Overlapping regions retain serial handling.",
        "Dense scenes reuse more resource references. Presets, resolution, DLSS and world settings are preserved.",
        "Session logs include worker and queue wait costs. Open FrameReport.cmd after a drive."
      ]
    }
  },
  {
    "version": "0.1.1",
    "date": "14.12.2026",
    "ru": {
      "title": "Память и отрисовка",
      "items": [
        "Лаунчер запускает RassolCore.exe. Пресеты, DLSS, генерация кадров и детализация текстур сохранены.",
        "На прошлом заезде расход видеопамяти превышал бюджет Windows на величину до 145 МиБ. В 4K при бюджете свыше 12 и до 16 ГиБ блоки памяти для текстур уменьшены со 128 до 64 МиБ. Пустые блоки проще освободить.",
        "В тесте на 12 блоках поиск места ускорился с 79 до 33 нс. Это время одного поиска. Влияние на весь кадр пока неизвестно.",
        "Перед отправкой команд на видеокарту ядро пропускает ненужную сортировку. В тесте без последующей записи этот этап занял 0,44 вместо 8,81 мкс. При поздней записи он стал на 2,3% медленнее.",
        "Проверку кэша примерно 19 тысяч шейдеров во время игры перенесли в фоновый поток. Повторные запросы на очистку объединяются.",
        "Журнал сеанса записывает время каждого базового кадра, ожидание видеокарты и простои очередей. Это поможет найти причину просадок."
      ],
      "status": "Заезд в 4K с DLSS Quality и NR выкл. На ровном участке в среднем 27,47 базовых FPS. На финальном городском отрезке — 20,59 FPS, в худшие пять секунд — 17,52 FPS."
    },
    "en": {
      "title": "Memory and rendering",
      "items": [
        "The launcher runs RassolCore.exe. Graphics presets, DLSS, frame generation and texture detail are unchanged.",
        "The last drive exceeded the Windows GPU memory budget by up to 145 MiB. At 4K with a budget above 12 and up to 16 GiB, texture heaps shrink from 128 to 64 MiB so empty blocks can be released sooner.",
        "In a test with 12 heaps, one allocation search took 33 ns, down from 79 ns. The effect on frame time is still unknown.",
        "Submission skips unnecessary sorting. With no subsequent writes, the test took 0.44 µs, down from 8.81 µs. A late write made this step 2.3% slower.",
        "An in-game cleanup scan of about 19,000 shaders now runs on a background thread. Repeated requests are combined.",
        "Session logs record individual base frame times, waits for the GPU and queue idle time to help diagnose slow frames."
      ],
      "status": "At 4K DLSS Quality with NR off, average base FPS fell from 27.47 to 20.59 on the final city stretch. The slowest five seconds averaged 17.52 FPS."
    }
  },
  {
    "version": "0.1.0",
    "date": "14.12.2026",
    "ru": {
      "title": "Первая сборка",
      "items": [
        "Отдельный лаунчер, собственные сохранения, моды, настройки и кэш.",
        "Четыре быстрых профиля графики и отдельный выбор масштаба. В «Ультра» сохранено сочетание разных уровней качества.",
        "Добавлен режим Super Quality с масштабом 85%.",
        "Оптимизированы привязка ресурсов, обработка текстур и пробуждение потоков чтения."
      ],
      "status": "Первый заезд в 4K с DLSS Quality дал медиану 26,97 базового FPS без NR и 19,48 с NR."
    },
    "en": {
      "title": "First build",
      "items": [
        "Standalone launcher with separate saves, mods, settings and cache.",
        "Four graphics presets with independent scaling. Ultra combines different quality levels.",
        "Added Super Quality at 85% resolution scale.",
        "Optimized resource binding, texture tracking and read queue wakeups."
      ],
      "status": "The initial 4K DLSS Quality drive recorded 26.97 median base FPS with NR off and 19.48 with NR on."
    }
  }
] as const
export const releaseVersion = releaseHistory[0].version
