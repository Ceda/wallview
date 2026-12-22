const LANGUAGES = { en: 0, cs: 1, fr: 2 } as const;

export type Language = keyof typeof LANGUAGES;

const STRINGS = {
  light: ["Lights", "Světla", "Éclairage"],
  cover: ["Blinds", "Žaluzie", "Stores"],
  climate: ["Climate", "Klima", "Climat"],
  house: ["Whole house", "Celý dům", "Toute la maison"],
  home: ["Home", "Domů", "Maison"],
  rooms: ["Rooms", "Místnosti", "Pièces"],
  other_lights: ["Other lights", "Další světla", "Autres lumières"],
  blinds: ["Blinds", "Žaluzie", "Stores"],
  on: ["On", "Zapnuto", "Allumé"],
  off: ["Off", "Vypnuto", "Éteint"],
  unavailable: ["Unavailable", "Nedostupné", "Indisponible"],
  not_responding: ["Not responding", "Nereaguje", "Ne répond pas"],
  turn_off: ["Turn off", "Zhasnout", "Éteindre"],
  undo: ["Undo", "Vrátit", "Annuler"],
  turned_off: ["Turned off", "Zhasnuto", "Éteint"],
  all_lights_off: ["All lights off", "Vše zhasnuto", "Tout est éteint"],
  connecting: ["Connecting to Home Assistant…", "Připojování k Home Assistantu…", "Connexion à Home Assistant…"],
  not_on_panel: ["Not shown on the panel", "Na panelu se nezobrazí", "Non affiché sur le panneau"],
  hold: ["Hold", "Podržte", "Maintenir"],
  more: ["More", "Další", "Plus"],
  opening: ["Opening", "Otevírá se", "Ouverture"],
  closing: ["Closing", "Zavírá se", "Fermeture"],
  lights_on_short: ["on", "svítí", "allumées"],
  tile_on: ["on", "svítí", ""],
  of: ["of", "z", "sur"],
  done: ["Done", "Spuštěno", "Lancé"],
  load_failed: ["The dashboard could not be loaded. Retrying…", "Dashboard se nepodařilo načíst. Zkouším znovu…", "Le tableau de bord n'a pas pu être chargé. Nouvel essai…"],
  connecting_short: ["Connecting…", "Připojování…", "Connexion…"],
  open_count: ["Open", "Otevřeno", "Ouvert"],
  to_home_assistant: ["to Home Assistant", "k Home Assistantu", "à Home Assistant"],
  brightness: ["Brightness", "Jas", "Luminosité"],
  warm: ["Warm", "Teplá", "Chaud"],
  neutral: ["Neutral", "Neutrální", "Neutre"],
  cool: ["Cool", "Studená", "Froid"],
  open_action: ["Open", "Otevřít", "Ouvrir"],
  close_action: ["Close", "Zavřít", "Fermer"],
  tilt: ["Slats", "Lamely", "Lames"],
  target: ["Target", "Cíl", "Consigne"],
  now: ["Now", "Teď", "Actuel"],
  modes: ["Modes", "Režimy", "Modes"],
  lock: ["Lock", "Zamknout", "Verrouiller"],
  unlock: ["Unlock", "Odemknout", "Déverrouiller"],
  closed_all: ["Closed", "Zavřeno", "Fermé"],
  locking: ["Locking…", "Zamyká se…", "Verrouillage…"],
  unlocking: ["Unlocking…", "Odemyká se…", "Déverrouillage…"],
  mode_off: ["Off", "Vypnuto", "Arrêt"],
  mode_heat: ["Heat", "Topení", "Chauffage"],
  mode_cool: ["Cool", "Chlazení", "Clim"],
  mode_heat_cool: ["Heat/Cool", "Top./Chl.", "Chaud/Fr."],
  mode_auto: ["Auto", "Auto", "Auto"],
  mode_dry: ["Dry", "Sušení", "Déshum."],
  mode_fan_only: ["Fan", "Větrání", "Ventil."],
  colour: ["Colour", "Barva", "Couleur"],
  white: ["White", "Bílá", "Blanc"],
  pastel: ["Pastel", "Pastelová", "Pastel"],
  vivid: ["Vivid", "Sytá", "Vif"],
  effect: ["Effect", "Efekt", "Effet"],
} satisfies Record<string, [en: string, cs: string, fr: string]>;

export type StringKey = keyof typeof STRINGS;

export const languageOf = (language: string | undefined): Language => {
  const lang = language?.toLowerCase() ?? "";
  if (lang.startsWith("cs")) return "cs";
  if (lang.startsWith("fr")) return "fr";
  return "en";
};

export const t = (language: string | undefined, key: StringKey): string => STRINGS[key]?.[LANGUAGES[languageOf(language)]];

const FRENCH_LIGHTS = { one: "lumière", other: "lumières" };

type Plurals = Record<Language, Partial<Record<Intl.LDMLPluralRule, string>> & { other: string }>;

const LIGHTS_ON: Plurals = {
  en: { one: "light on", other: "lights on" },
  cs: { one: "světlo svítí", few: "světla svítí", many: "světla svítí", other: "světel svítí" },
  fr: FRENCH_LIGHTS,
};

const pluralRules = new Map<string, Intl.PluralRules>();

const LIGHTS: Plurals = {
  en: { one: "light", other: "lights" },
  cs: { one: "světlo", few: "světla", many: "světla", other: "světel" },
  fr: FRENCH_LIGHTS,
};

const plural = (language: string | undefined, count: number, table: Plurals): string => {
  const lang = languageOf(language);
  let rules = pluralRules.get(lang);
  if (!rules) {
    rules = new Intl.PluralRules(lang);
    pluralRules.set(lang, rules);
  }
  const forms = table[lang];
  return forms[rules.select(count)] ?? forms.other;
};

export const lightsOn = (language: string | undefined, count: number): string => plural(language, count, LIGHTS_ON);

export const lights = (language: string | undefined, count: number): string => `${count} ${plural(language, count, LIGHTS)}`;
