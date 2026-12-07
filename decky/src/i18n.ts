/**
 * Panel strings. The interface language follows Steam's UI language unless the
 * user picks one in the panel; Dixie's answer language is a separate setting.
 */
export type UiLang = "en" | "ru";
export type UiLangSetting = "auto" | UiLang;

const en = {
  name: "Dixie",
  status: {
    connecting: "connecting…",
    idle: "online",
    listening: "listening",
    thinking: "thinking…",
    looking: "looking at the screen…",
    speaking: "speaking",
    error: "error",
  },
  coreDown: "Dixie's core isn't running",
  needKey: "needs a Gemini key",
  holdButton: (b: string) => `hold ${b}`,
  sayName: "say “Dixie”",
  noGame: "no game detected",
  minutes: (n: number) => `${n} min`,
  hours: (n: number) => `${n} h`,

  controls: "Controls",
  showScreen: "📸 Show the screen",
  callHow: "How to call Dixie",
  modes: { ptt: "Button", wake: "Voice: “Dixie”", auto: "Always listening" },
  modeWake: "Say “Dixie, …”. The mic stays open, about 2% CPU",
  modeAuto: "Dixie hears everything, including game audio",
  modePtt: (b: string) => `Hold ${b} while you talk`,
  button: "Button",
  avatar: "Avatar",
  avatarBy: (author: string) => `by ${author}`,
  avatarDesc: "Add your own: see docs/avatars.md in the Dixie repo",
  overlay: "Overlay",
  overlayDesc: "Dixie in a screen corner while she listens or talks",
  corner: "Corner",
  corners: { "top-right": "Top right", "top-left": "Top left", "bottom-right": "Bottom right", "bottom-left": "Bottom left" },
  answerLang: "Answer language",
  answerLangDesc: "Applies after the current answer",
  answerAuto: "Same as mine",
  voice: "Voice",
  voiceDesc: "Applies after the current answer; Dixie says a line in the new voice",
  voiceDefault: "Default",
  moods: {
    Zephyr: "bright", Kore: "firm", Leda: "youthful", Aoede: "breezy", Callirrhoe: "easy-going",
    Autonoe: "bright", Despina: "smooth", Erinome: "clear", Laomedeia: "upbeat", Achernar: "soft",
    Gacrux: "mature", Pulcherrima: "forward", Vindemiatrix: "gentle", Sulafat: "warm",
    Puck: "upbeat", Charon: "informative", Fenrir: "excitable", Orus: "firm", Enceladus: "breathy",
    Iapetus: "clear", Umbriel: "easy-going", Algieba: "smooth", Algenib: "gravelly", Rasalgethi: "storyteller",
    Alnilam: "firm", Schedar: "even", Achird: "friendly", Zubenelgenubi: "casual", Sadachbia: "lively",
    Sadaltager: "knowledgeable",
  } as Record<string, string>,
  noSpoilers: "No spoilers",
  spoilersHints: "A hint first, the solution if you ask",
  spoilersDirect: "Dixie gives the solution right away",
  uiLang: "Interface language",
  uiLangAuto: "As in Steam",

  memory: "Memory",
  remember: "Remember conversations",
  rememberDesc: "Notes per game: where you are, what you're stuck on, which hints you already got",
  about: (game: string | null) => (game ? `about “${game}”` : "outside games"),
  memoryEmpty: (about: string) => `Nothing yet ${about}. Notes appear a couple of minutes after a conversation.`,
  memoryShow: (about: string) => `🧠 What Dixie remembers ${about}`,
  memoryHide: "Hide notes",
  updated: "updated",
  today: "today",
  yesterday: "yesterday",
  daysAgo: (n: number) => `${n} days ago`,
  forget: "Forget",
  forgetAbout: (about: string) => `Forget ${about}`,
  forgetNotesTitle: "Forget the notes?",
  forgetNotesDesc: (about: string) => `Dixie will forget everything she remembers ${about}.`,
  cancel: "Cancel",
  back: "Back",

  portBusy: "Port 7777 is taken by another Dixie core (an old service?). Stop it: systemctl --user disable --now dixie",
  coreStarting: "The core is running, connecting…",
  coreStopped: (status: string, log: string) => `The core stopped (${status}). Log: ${log}`,
  restartCore: "Restart the core",

  key: "Gemini key",
  keyIntro:
    "Dixie talks through Google Gemini and needs your own key. It takes a minute to create in Google AI Studio with your Google account.",
  keyWorks: (hint: string) => `✓ key ${hint} works`,
  fromPhone: "📱 Enter from phone",
  orHere: "or here, on the Deck",
  getKey: "Get a key: aistudio.google.com",
  pasteKey: "Paste the key",
  pasteKeyDesc: "From Google AI Studio: AIza… or AQ.…",
  checking: "Checking…",
  save: "Save",
  changeKey: "Change key",
  forgetKey: "Forget key",
  forgetKeyTitle: "Forget the Gemini key?",
  forgetKeyDesc: "Dixie goes quiet until you enter a key again.",
  pairingStarting: "Preparing the link…",
  pairingHelp:
    "Point your phone's camera at the code, open the link, paste the key and tap “Send to Deck”. The phone must be on the same Wi-Fi. The link works for 10 minutes.",
  pairingTrouble:
    "Doesn't open? Turn on Wi-Fi on the phone (not mobile data) and turn off VPN. On guest and public networks devices can't see each other: tap “Cancel” and enter the key on the Deck.",
};

export type Strings = typeof en;

const ru: Strings = {
  name: "Дикси",
  status: {
    connecting: "подключаюсь…",
    idle: "на связи",
    listening: "слушаю",
    thinking: "думаю…",
    looking: "смотрю на экран…",
    speaking: "говорю",
    error: "ошибка",
  },
  coreDown: "ядро Дикси не запущено",
  needKey: "нужен ключ Gemini",
  holdButton: (b) => `держи ${b}`,
  sayName: "скажи «Дикси»",
  noGame: "игра не найдена",
  minutes: (n) => `${n} мин`,
  hours: (n) => `${n} ч`,

  controls: "Управление",
  showScreen: "📸 Показать экран",
  callHow: "Как звать Дикси",
  modes: { ptt: "Кнопкой", wake: "Голосом: «Дикси»", auto: "Слушает всегда" },
  modeWake: "Скажи «Дикси, …». Микрофон открыт всегда, около 2% CPU",
  modeAuto: "Дикси слышит всё, включая звук игры",
  modePtt: (b) => `Держи ${b}, пока говоришь`,
  button: "Кнопка",
  avatar: "Аватар",
  avatarBy: (author) => `автор: ${author}`,
  avatarDesc: "Свой аватар: docs/avatars.md в репозитории Dixie",
  overlay: "Окно поверх игры",
  overlayDesc: "Дикси в углу экрана, пока слушает или говорит",
  corner: "Угол",
  corners: { "top-right": "Справа сверху", "top-left": "Слева сверху", "bottom-right": "Справа снизу", "bottom-left": "Слева снизу" },
  answerLang: "Язык ответов",
  answerLangDesc: "Сменится после текущего ответа",
  answerAuto: "Как я говорю",
  voice: "Голос",
  voiceDesc: "Сменится после текущего ответа, Дикси скажет фразу новым голосом",
  voiceDefault: "По умолчанию",
  moods: {
    Zephyr: "яркий", Kore: "уверенный", Leda: "юный", Aoede: "лёгкий", Callirrhoe: "спокойный",
    Autonoe: "звонкий", Despina: "плавный", Erinome: "чёткий", Laomedeia: "бодрый", Achernar: "мягкий",
    Gacrux: "зрелый", Pulcherrima: "напористый", Vindemiatrix: "нежный", Sulafat: "тёплый",
    Puck: "бодрый", Charon: "деловой", Fenrir: "азартный", Orus: "уверенный", Enceladus: "с придыханием",
    Iapetus: "чёткий", Umbriel: "спокойный", Algieba: "плавный", Algenib: "хрипловатый", Rasalgethi: "рассказчик",
    Alnilam: "твёрдый", Schedar: "ровный", Achird: "дружелюбный", Zubenelgenubi: "небрежный", Sadachbia: "живой",
    Sadaltager: "знающий",
  },
  noSpoilers: "Без спойлеров",
  spoilersHints: "Сначала намёк, решение — если попросишь",
  spoilersDirect: "Дикси сразу говорит решение",
  uiLang: "Язык интерфейса",
  uiLangAuto: "Как в Steam",

  memory: "Память",
  remember: "Помнить разговоры",
  rememberDesc: "Заметки по каждой игре: где ты, на чём застрял, какие подсказки уже были",
  about: (game) => (game ? `про «${game}»` : "вне игр"),
  memoryEmpty: (about) => `Пока пусто ${about}. Заметки появятся через пару минут после разговора.`,
  memoryShow: (about) => `🧠 Что Дикси помнит ${about}`,
  memoryHide: "Скрыть заметки",
  updated: "обновлено",
  today: "сегодня",
  yesterday: "вчера",
  daysAgo: (n) => `${n} дн. назад`,
  forget: "Забыть",
  forgetAbout: (about) => `Забыть ${about}`,
  forgetNotesTitle: "Забыть заметки?",
  forgetNotesDesc: (about) => `Дикси забудет всё, что помнит ${about}.`,
  cancel: "Отмена",
  back: "Назад",

  portBusy: "Порт 7777 занят другим ядром Дикси (старый сервис?). Останови его: systemctl --user disable --now dixie",
  coreStarting: "Ядро запущено, подключаюсь…",
  coreStopped: (status, log) => `Ядро остановилось (${status}). Лог: ${log}`,
  restartCore: "Перезапустить ядро",

  key: "Ключ Gemini",
  keyIntro:
    "Дикси говорит через Google Gemini. Нужен свой ключ: создаётся за минуту в Google AI Studio под твоим Google-аккаунтом.",
  keyWorks: (hint) => `✓ ключ ${hint} работает`,
  fromPhone: "📱 Ввести с телефона",
  orHere: "или здесь, на Deck",
  getKey: "Получить ключ: aistudio.google.com",
  pasteKey: "Вставь ключ",
  pasteKeyDesc: "Из Google AI Studio: AIza… или AQ.…",
  checking: "Проверяю…",
  save: "Сохранить",
  changeKey: "Сменить ключ",
  forgetKey: "Забыть ключ",
  forgetKeyTitle: "Забыть ключ Gemini?",
  forgetKeyDesc: "Дикси замолчит, пока не введёшь ключ снова.",
  pairingStarting: "Готовлю ссылку…",
  pairingHelp:
    "Наведи камеру телефона на код, открой ссылку, вставь ключ и нажми «Отправить на Deck». Телефон должен быть в той же Wi-Fi сети. Ссылка работает 10 минут.",
  pairingTrouble:
    "Не открывается? Включи на телефоне Wi-Fi (не мобильный интернет) и выключи VPN. В гостевых и публичных сетях устройства не видят друг друга: тогда нажми «Отмена» и введи ключ на Deck.",
};

const STRINGS: Record<UiLang, Strings> = { en, ru };

/** Steam's own UI language: LocalizationManager is Steam's, navigator is the fallback. */
export function steamLang(): UiLang {
  const w = window as unknown as { LocalizationManager?: { m_rgLocalesToUse?: string[] } };
  const loc = w.LocalizationManager?.m_rgLocalesToUse?.[0] ?? navigator.language ?? "en";
  return loc.toLowerCase().startsWith("ru") ? "ru" : "en";
}

export function resolveLang(setting: UiLangSetting): UiLang {
  return setting === "auto" ? steamLang() : setting;
}

export function strings(lang: UiLang): Strings {
  return STRINGS[lang];
}
