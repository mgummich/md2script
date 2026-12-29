use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LookupResponse {
    pub query: String,
    pub part_of_speech: String,
    pub definition: Option<String>,
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
    pub rhymes: Vec<String>,
    pub completions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrammarReport {
    pub total_words: usize,
    pub adverb_count: usize,
    pub adjective_count: usize,
    pub verb_count: usize,
    pub weak_verb_count: usize,
    pub noun_count: usize,
    pub top_adverbs: Vec<(String, usize)>,
    pub top_weak_verbs: Vec<(String, usize)>,
}

struct LexEntry {
    word: &'static str,
    pos: &'static str,
    def: &'static str,
    syns: &'static [&'static str],
    ants: &'static [&'static str],
}

const THESAURUS: &[LexEntry] = &[
    LexEntry {
        word: "walk",
        pos: "verb",
        def: "Move on foot at a steady pace.",
        syns: &[
            "stride", "trudge", "pace", "stroll", "prowl", "stalk", "amble", "march", "limp",
            "shuffle",
        ],
        ants: &["sprint", "halt", "freeze", "stand"],
    },
    LexEntry {
        word: "run",
        pos: "verb",
        def: "Move swiftly on foot.",
        syns: &[
            "sprint", "bolt", "dash", "scramble", "charge", "dart", "flee", "race", "hurtle",
        ],
        ants: &["crawl", "linger", "stroll", "halt"],
    },
    LexEntry {
        word: "look",
        pos: "verb",
        def: "Direct one's gaze in a specified direction.",
        syns: &[
            "stare", "glance", "peer", "glare", "scan", "study", "squint", "gaze", "eye", "survey",
        ],
        ants: &["avert", "ignore", "overlook"],
    },
    LexEntry {
        word: "watch",
        pos: "verb",
        def: "Observe attentively over a period of time.",
        syns: &[
            "observe",
            "track",
            "monitor",
            "tail",
            "study",
            "clock",
            "scrutinize",
            "guard",
        ],
        ants: &["ignore", "disregard", "blink"],
    },
    LexEntry {
        word: "stare",
        pos: "verb",
        def: "Look fixedly with wide-open eyes.",
        syns: &["glare", "gawk", "gaze", "gape", "bore", "fixate", "leer"],
        ants: &["glance", "peek", "avert"],
    },
    LexEntry {
        word: "say",
        pos: "verb",
        def: "Utter words to convey information or emotion.",
        syns: &[
            "whisper", "murmur", "snap", "mutter", "bark", "declare", "hiss", "sigh", "deadpan",
            "rasp",
        ],
        ants: &["listen", "hush", "suppress"],
    },
    LexEntry {
        word: "whisper",
        pos: "verb",
        def: "Speak very softly using one's breath.",
        syns: &[
            "murmur", "breathe", "hiss", "mutter", "mouth", "sigh", "confide",
        ],
        ants: &["bellow", "roar", "shout"],
    },
    LexEntry {
        word: "shout",
        pos: "verb",
        def: "Utter a loud cry or call.",
        syns: &[
            "roar", "bellow", "holler", "shriek", "bark", "yell", "thunder", "cry",
        ],
        ants: &["whisper", "murmur", "breathe"],
    },
    LexEntry {
        word: "laugh",
        pos: "verb",
        def: "Make spontaneous sounds expressing amusement or scorn.",
        syns: &[
            "chuckle", "snicker", "cackle", "giggle", "chortle", "guffaw", "scoff", "grin",
        ],
        ants: &["sob", "weep", "scowl"],
    },
    LexEntry {
        word: "smile",
        pos: "verb",
        def: "Form one's features into a pleased or wry expression.",
        syns: &["grin", "smirk", "beam", "simper", "leer", "brighten"],
        ants: &["scowl", "frown", "grimace"],
    },
    LexEntry {
        word: "frown",
        pos: "verb",
        def: "Furrow one's brow in displeasure or concentration.",
        syns: &["scowl", "glower", "grimace", "wince", "glare", "pout"],
        ants: &["beam", "grin", "smile"],
    },
    LexEntry {
        word: "cry",
        pos: "verb",
        def: "Shed tears in distress, pain, or sorrow.",
        syns: &["weep", "sob", "whimper", "wail", "snivel", "choke"],
        ants: &["laugh", "beam", "rejoice"],
    },
    LexEntry {
        word: "hit",
        pos: "verb",
        def: "Bring a hand or weapon into sharp contact with something.",
        syns: &[
            "strike", "slam", "smash", "smack", "batter", "club", "wallop", "jab", "crack",
        ],
        ants: &["caress", "miss", "shield"],
    },
    LexEntry {
        word: "fight",
        pos: "verb",
        def: "Take part in a violent struggle involving physical blows.",
        syns: &[
            "brawl", "grapple", "clash", "wrestle", "scuffle", "duel", "spar",
        ],
        ants: &["yield", "surrender", "truce"],
    },
    LexEntry {
        word: "shoot",
        pos: "verb",
        def: "Discharge a projectile from a weapon.",
        syns: &["fire", "blast", "snipe", "squeeze", "unload", "peppered"],
        ants: &["holster", "lower", "cease"],
    },
    LexEntry {
        word: "grab",
        pos: "verb",
        def: "Grasp or seize suddenly and roughly.",
        syns: &[
            "snatch", "seize", "clutch", "wrench", "collar", "hook", "nab",
        ],
        ants: &["drop", "release", "unhand"],
    },
    LexEntry {
        word: "hold",
        pos: "verb",
        def: "Grasp, carry, or support with hands or arms.",
        syns: &[
            "clutch", "grip", "clasp", "cradle", "clench", "pin", "brandish",
        ],
        ants: &["drop", "release", "fling"],
    },
    LexEntry {
        word: "throw",
        pos: "verb",
        def: "Propel something through the air with force.",
        syns: &[
            "hurl", "fling", "toss", "lob", "launch", "chuck", "heave", "pitch",
        ],
        ants: &["catch", "snatch", "keep"],
    },
    LexEntry {
        word: "break",
        pos: "verb",
        def: "Separate into pieces as a result of impact or strain.",
        syns: &[
            "shatter", "fracture", "splinter", "snap", "crack", "rupture", "crush",
        ],
        ants: &["mend", "fuse", "repair"],
    },
    LexEntry {
        word: "cut",
        pos: "verb",
        def: "Make an opening or incision with a sharp edge.",
        syns: &[
            "slice", "slash", "carve", "sever", "nick", "gash", "shear", "cleave",
        ],
        ants: &["stitch", "bind", "join"],
    },
    LexEntry {
        word: "pull",
        pos: "verb",
        def: "Exert force to draw something closer.",
        syns: &["yank", "drag", "haul", "wrench", "tug", "jerk", "pry"],
        ants: &["shove", "thrust", "push"],
    },
    LexEntry {
        word: "push",
        pos: "verb",
        def: "Exert force to move something away.",
        syns: &[
            "shove", "thrust", "nudge", "ram", "jostle", "press", "shoulder",
        ],
        ants: &["yank", "haul", "pull"],
    },
    LexEntry {
        word: "turn",
        pos: "verb",
        def: "Move or rotate to face a new direction.",
        syns: &["pivot", "spin", "whirl", "swivel", "wheel", "twist", "veer"],
        ants: &["freeze", "continue", "lock"],
    },
    LexEntry {
        word: "open",
        pos: "verb",
        def: "Move a door or lid so as to allow passage or view.",
        syns: &[
            "unlatch", "swing", "crack", "pry", "unseal", "unlock", "fling",
        ],
        ants: &["slam", "bolt", "latch", "shut"],
    },
    LexEntry {
        word: "close",
        pos: "verb",
        def: "Move so as to cover an opening.",
        syns: &["slam", "shut", "latch", "bolt", "seal", "snap"],
        ants: &["open", "unlatch", "crack"],
    },
    LexEntry {
        word: "enter",
        pos: "verb",
        def: "Come or go into a place.",
        syns: &[
            "barge",
            "slip",
            "stride",
            "burst",
            "creep",
            "infiltrate",
            "step",
        ],
        ants: &["exit", "bolt", "depart", "flee"],
    },
    LexEntry {
        word: "leave",
        pos: "verb",
        def: "Go away from a place.",
        syns: &[
            "depart", "slip", "retreat", "storm", "vanish", "withdraw", "flee",
        ],
        ants: &["arrive", "enter", "linger", "stay"],
    },
    LexEntry {
        word: "drive",
        pos: "verb",
        def: "Operate and control the direction and speed of a motor vehicle.",
        syns: &[
            "steer", "careen", "cruise", "gun", "swerve", "barrel", "weave",
        ],
        ants: &["park", "stall", "idle"],
    },
    LexEntry {
        word: "search",
        pos: "verb",
        def: "Try to find something by looking carefully.",
        syns: &[
            "rifles", "ransack", "scour", "comb", "sweep", "frisk", "probe",
        ],
        ants: &["overlook", "abandon", "hide"],
    },
    LexEntry {
        word: "shake",
        pos: "verb",
        def: "Tremble or vibrate rapidly.",
        syns: &[
            "tremble", "shiver", "quiver", "shudder", "rattle", "convulse", "jolt",
        ],
        ants: &["steady", "still", "anchor"],
    },
    LexEntry {
        word: "hide",
        pos: "verb",
        def: "Put or keep out of sight.",
        syns: &[
            "conceal", "stash", "crouch", "duck", "bury", "mask", "veil", "lurk",
        ],
        ants: &["expose", "reveal", "uncover"],
    },
    LexEntry {
        word: "shine",
        pos: "verb",
        def: "Give out a bright or reflected light.",
        syns: &[
            "gleam", "glint", "flicker", "glimmer", "flare", "blaze", "shimmer", "glow",
        ],
        ants: &["dim", "fade", "darken"],
    },
    LexEntry {
        word: "burn",
        pos: "verb",
        def: "Flame or glow while consuming fuel.",
        syns: &[
            "smolder",
            "char",
            "scorch",
            "sear",
            "blaze",
            "incinerate",
            "flare",
        ],
        ants: &["quench", "douse", "freeze"],
    },
    LexEntry {
        word: "stop",
        pos: "verb",
        def: "Come to an end or cease motion.",
        syns: &[
            "freeze", "halt", "stall", "brake", "hesitate", "cease", "check",
        ],
        ants: &["surge", "advance", "proceed"],
    },
    LexEntry {
        word: "fall",
        pos: "verb",
        def: "Move downward rapidly and without control.",
        syns: &[
            "plummet", "collapse", "tumble", "crumple", "plunge", "topple", "slump", "drop",
        ],
        ants: &["rise", "climb", "soar"],
    },
    LexEntry {
        word: "rise",
        pos: "verb",
        def: "Move from a lower position to a higher one.",
        syns: &[
            "climb",
            "surge",
            "ascend",
            "tower",
            "straighten",
            "emerge",
            "soar",
        ],
        ants: &["sink", "plummet", "collapse"],
    },
    LexEntry {
        word: "angry",
        pos: "adjective",
        def: "Feeling or showing strong annoyance, displeasure, or hostility.",
        syns: &[
            "furious", "livid", "seething", "irate", "incensed", "bitter", "wrathful", "hostile",
        ],
        ants: &["calm", "serene", "gentle"],
    },
    LexEntry {
        word: "afraid",
        pos: "adjective",
        def: "Feeling fear, anxiety, or dread.",
        syns: &[
            "terrified",
            "rattled",
            "panicked",
            "petrified",
            "uneasy",
            "shaken",
            "wary",
        ],
        ants: &["bold", "fearless", "composed"],
    },
    LexEntry {
        word: "sad",
        pos: "adjective",
        def: "Feeling or showing sorrow.",
        syns: &[
            "bleak",
            "hollow",
            "crestfallen",
            "forlorn",
            "grief-stricken",
            "somber",
            "mournful",
        ],
        ants: &["elated", "buoyant", "joyful"],
    },
    LexEntry {
        word: "happy",
        pos: "adjective",
        def: "Feeling or showing pleasure or contentment.",
        syns: &[
            "elated", "radiant", "giddy", "buoyant", "jubilant", "relieved", "beaming",
        ],
        ants: &["bleak", "miserable", "grim"],
    },
    LexEntry {
        word: "dark",
        pos: "adjective",
        def: "With little or no light.",
        syns: &[
            "pitch-black",
            "shadowy",
            "dim",
            "murky",
            "sunless",
            "gloomy",
            "ink-black",
        ],
        ants: &["bright", "radiant", "sunlit"],
    },
    LexEntry {
        word: "bright",
        pos: "adjective",
        def: "Giving out or reflecting a lot of light.",
        syns: &[
            "blinding",
            "vivid",
            "luminous",
            "glaring",
            "brilliant",
            "searing",
            "gleaming",
        ],
        ants: &["dim", "murky", "dark"],
    },
    LexEntry {
        word: "quiet",
        pos: "adjective",
        def: "Making little or no noise.",
        syns: &[
            "hushed",
            "muted",
            "silent",
            "still",
            "soundless",
            "muffled",
            "dead-quiet",
        ],
        ants: &["deafening", "thunderous", "raucous"],
    },
    LexEntry {
        word: "loud",
        pos: "adjective",
        def: "Producing much noise.",
        syns: &[
            "deafening",
            "thunderous",
            "piercing",
            "blaring",
            "booming",
            "ear-splitting",
        ],
        ants: &["hushed", "whispered", "faint"],
    },
    LexEntry {
        word: "cold",
        pos: "adjective",
        def: "Of or at a low temperature.",
        syns: &[
            "frigid",
            "bitter",
            "icy",
            "frostbitten",
            "glacial",
            "biting",
            "bone-chilling",
        ],
        ants: &["sweltering", "scorching", "warm"],
    },
    LexEntry {
        word: "fast",
        pos: "adjective",
        def: "Moving or capable of moving at high speed.",
        syns: &[
            "blistering",
            "rapid",
            "swift",
            "breakneck",
            "fleet",
            "brisk",
            "headlong",
        ],
        ants: &["sluggish", "unhurried", "slow"],
    },
    LexEntry {
        word: "slow",
        pos: "adjective",
        def: "Moving or operating at a low speed.",
        syns: &[
            "sluggish",
            "deliberate",
            "unhurried",
            "measured",
            "halting",
            "languid",
        ],
        ants: &["swift", "rapid", "brisk"],
    },
    LexEntry {
        word: "old",
        pos: "adjective",
        def: "Having lived or existed for a long time.",
        syns: &[
            "weathered",
            "worn",
            "ancient",
            "rusted",
            "frayed",
            "aged",
            "decayed",
        ],
        ants: &["pristine", "fresh", "new"],
    },
    LexEntry {
        word: "big",
        pos: "adjective",
        def: "Of considerable size, extent, or intensity.",
        syns: &[
            "massive",
            "towering",
            "vast",
            "cavernous",
            "hulking",
            "colossal",
            "immense",
        ],
        ants: &["cramped", "tiny", "narrow"],
    },
    LexEntry {
        word: "small",
        pos: "adjective",
        def: "Of a size that is less than normal.",
        syns: &[
            "cramped", "tight", "modest", "compact", "minute", "slender", "narrow",
        ],
        ants: &["vast", "immense", "massive"],
    },
    LexEntry {
        word: "night",
        pos: "noun",
        def: "The period of darkness between sunset and sunrise.",
        syns: &[
            "midnight",
            "dusk",
            "twilight",
            "darkness",
            "nightfall",
            "witching hour",
        ],
        ants: &["dawn", "daylight", "noon"],
    },
    LexEntry {
        word: "light",
        pos: "noun",
        def: "Illumination that makes things visible.",
        syns: &[
            "glow", "beam", "glare", "beacon", "strobe", "ember", "radiance", "halo",
        ],
        ants: &["shadow", "gloom", "darkness"],
    },
    LexEntry {
        word: "shadow",
        pos: "noun",
        def: "A dark area or shape produced by a body blocking light.",
        syns: &[
            "silhouette",
            "shade",
            "penumbra",
            "gloom",
            "outline",
            "specter",
        ],
        ants: &["spotlight", "glare", "sunbeam"],
    },
    LexEntry {
        word: "silence",
        pos: "noun",
        def: "Complete absence of sound.",
        syns: &["hush", "stillness", "quiet", "lull", "dead air", "calm"],
        ants: &["clamor", "uproar", "din"],
    },
    LexEntry {
        word: "fear",
        pos: "noun",
        def: "An unpleasant emotion caused by threat or danger.",
        syns: &[
            "dread",
            "panic",
            "terror",
            "unease",
            "trepidation",
            "alarm",
            "vertigo",
        ],
        ants: &["courage", "resolve", "calm"],
    },
    LexEntry {
        word: "room",
        pos: "noun",
        def: "Space that can be occupied inside a building.",
        syns: &[
            "chamber", "vault", "alcove", "parlor", "bunker", "cell", "cabin", "ward",
        ],
        ants: &["expanse", "outdoors"],
    },
    LexEntry {
        word: "street",
        pos: "noun",
        def: "A public road in a city or town.",
        syns: &[
            "alley",
            "boulevard",
            "avenue",
            "lane",
            "thoroughfare",
            "pavement",
        ],
        ants: &["interior", "indoors"],
    },
    LexEntry {
        word: "gun",
        pos: "noun",
        def: "A weapon incorporating a metal tube from which bullets are propelled.",
        syns: &["pistol", "revolver", "sidearm", "rifle", "firearm", "piece"],
        ants: &["shield", "armor"],
    },
    LexEntry {
        word: "car",
        pos: "noun",
        def: "A four-wheeled road vehicle.",
        syns: &[
            "sedan",
            "coupe",
            "cruiser",
            "hatchback",
            "pickup",
            "rig",
            "wreck",
        ],
        ants: &[],
    },
];

const FALLBACK_RHYME_WORDS: &[&str] = &[
    "ache", "awake", "bake", "brake", "break", "cake", "drake", "fake", "flake", "lake", "make",
    "quake", "rake", "sake", "shake", "snake", "stake", "steak", "take", "wake", "bright", "bite",
    "cite", "fight", "flight", "fright", "height", "kite", "knight", "light", "might", "night",
    "plight", "quite", "right", "sight", "site", "slight", "spite", "tight", "white", "write",
    "cold", "bold", "fold", "gold", "hold", "mold", "old", "rolled", "scold", "sold", "told",
    "unfold", "day", "away", "bay", "clay", "decay", "delay", "display", "eight", "fate",
    "freight", "fray", "gate", "gray", "late", "lay", "may", "pay", "play", "pray", "ray", "relay",
    "say", "slay", "spray", "stay", "straight", "stray", "sway", "tray", "wait", "way", "weight",
    "dead", "bed", "bread", "dread", "fed", "fled", "head", "led", "read", "red", "said", "shed",
    "shred", "sled", "spread", "thread", "tread", "deep", "asleep", "cheap", "creep", "keep",
    "leap", "peep", "reap", "seep", "sheep", "sleep", "steep", "sweep", "weep", "door", "before",
    "bore", "core", "explore", "floor", "four", "ignore", "lore", "more", "oar", "pour", "restore",
    "roar", "score", "shore", "soar", "sore", "store", "swore", "tore", "war", "wore", "fire",
    "admire", "choir", "conspire", "desire", "dire", "empire", "expire", "higher", "hire",
    "inspire", "liar", "mire", "prior", "require", "retire", "spire", "tire", "wire", "glass",
    "brass", "class", "grass", "mass", "pass", "surpass", "heart", "apart", "art", "cart", "chart",
    "dart", "depart", "impart", "mart", "part", "smart", "start", "ice", "advice", "dice",
    "device", "mice", "nice", "price", "rice", "slice", "spice", "twice", "vice", "line", "align",
    "brine", "combine", "confine", "decline", "define", "design", "dine", "divine", "fine",
    "incline", "mine", "nine", "outline", "pine", "refine", "resign", "shine", "shrine", "sign",
    "spine", "twine", "vine", "whine", "wine", "mind", "behind", "bind", "blind", "find", "grind",
    "kind", "remind", "rewind", "signed", "unwind", "wind", "rain", "brain", "chain", "crane",
    "drain", "explain", "gain", "grain", "lane", "main", "pain", "plain", "remain", "refrain",
    "reign", "retain", "stain", "strain", "train", "vain", "vein", "run", "begun", "done", "fun",
    "gun", "none", "one", "outdone", "shun", "son", "spun", "stun", "sun", "ton", "undone", "won",
    "sea", "agree", "be", "decree", "degree", "fee", "flee", "free", "glee", "key", "knee", "plea",
    "see", "spree", "tea", "three", "tree", "sound", "around", "astound", "bound", "compound",
    "found", "ground", "hound", "mound", "pound", "profound", "rebound", "resound", "round",
    "surround", "unbound", "wound", "crown", "down", "drown", "frown", "gown", "town", "stone",
    "alone", "atone", "bone", "clone", "cone", "drone", "groan", "known", "loan", "moan", "own",
    "phone", "prone", "shown", "throne", "tone", "unknown", "zone", "time", "chime", "climb",
    "crime", "dime", "grime", "lime", "mime", "prime", "rhyme", "slime", "sublime", "through",
    "blue", "clue", "crew", "cue", "do", "drew", "due", "flew", "grew", "knew", "new", "shoe",
    "threw", "true", "two", "view", "who", "you", "though", "blow", "crow", "dough", "flow", "foe",
    "glow", "go", "grow", "know", "low", "row", "show", "slow", "snow", "throw", "toe", "tough",
    "bluff", "cuff", "enough", "puff", "rough", "stuff", "thought", "bought", "brought", "caught",
    "fought", "ought", "sought", "taught", "walk", "chalk", "stalk", "talk",
];

struct LexiconIndex {
    words: Vec<String>,
    rhyme_buckets: HashMap<String, Vec<u32>>,
    headwords: HashMap<&'static str, usize>,
    reverse_syns: HashMap<String, Vec<usize>>,
}

static LEXICON: OnceLock<LexiconIndex> = OnceLock::new();

fn lexicon_index() -> &'static LexiconIndex {
    LEXICON.get_or_init(|| {
        let mut set: HashSet<String> = FALLBACK_RHYME_WORDS
            .iter()
            .map(|w| w.to_ascii_lowercase())
            .collect();
        let mut headwords = HashMap::with_capacity(THESAURUS.len());
        let mut reverse_syns: HashMap<String, Vec<usize>> = HashMap::new();

        for (idx, e) in THESAURUS.iter().enumerate() {
            headwords.insert(e.word, idx);
            set.insert(e.word.to_ascii_lowercase());
            for &s in e.syns {
                let lower_syn = s.to_ascii_lowercase();
                if !s.contains(' ') && !s.contains('-') {
                    set.insert(lower_syn.clone());
                }
                let list = reverse_syns.entry(lower_syn).or_default();
                if list.last().copied() != Some(idx) {
                    list.push(idx);
                }
            }
            for &a in e.ants {
                if !a.contains(' ') && !a.contains('-') {
                    set.insert(a.to_ascii_lowercase());
                }
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        for sys_path in ["/usr/share/dict/words", "/usr/dict/words"] {
            if let Ok(raw) = std::fs::read_to_string(sys_path) {
                for line in raw.lines() {
                    let w = line.trim();
                    if (3..=14).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()) {
                        set.insert(w.to_string());
                    }
                }
                break;
            }
        }

        let mut words: Vec<String> = set.into_iter().collect();
        words.sort_unstable();

        let core_set: HashSet<&str> = FALLBACK_RHYME_WORDS.iter().copied().collect();
        let mut rhyme_buckets: HashMap<String, Vec<u32>> = HashMap::with_capacity(2048);
        for (idx, w) in words.iter().enumerate() {
            let sig = g2p_rhyme_signature(w);
            if !sig.is_empty() {
                rhyme_buckets.entry(sig).or_default().push(idx as u32);
            }
        }
        for bucket in rhyme_buckets.values_mut() {
            bucket.sort_by(|&ia, &ib| {
                let a = words[ia as usize].as_str();
                let b = words[ib as usize].as_str();
                let a_not_core = !core_set.contains(a);
                let b_not_core = !core_set.contains(b);
                a_not_core
                    .cmp(&b_not_core)
                    .then_with(|| a.len().cmp(&b.len()))
                    .then_with(|| a.cmp(b))
            });
        }

        LexiconIndex {
            words,
            rhyme_buckets,
            headwords,
            reverse_syns,
        }
    })
}

/// Offline dictionary, screenwriter action thesaurus, and phonetic rhyme lookup.
pub fn lookup_word(raw_query: &str) -> LookupResponse {
    let q = raw_query
        .trim()
        .trim_start_matches('/')
        .to_ascii_lowercase();
    if q.is_empty() {
        return LookupResponse {
            query: String::new(),
            part_of_speech: "unknown".into(),
            definition: None,
            synonyms: Vec::new(),
            antonyms: Vec::new(),
            rhymes: Vec::new(),
            completions: Vec::new(),
        };
    }

    let lex = lexicon_index();
    let mut pos = classify_pos_word(&q).to_string();
    let mut definition = None;
    let mut synonyms: Vec<String> = Vec::new();
    let mut antonyms: Vec<String> = Vec::new();

    if let Some(&entry_idx) = lex.headwords.get(q.as_str()) {
        let entry = &THESAURUS[entry_idx];
        pos = entry.pos.to_string();
        definition = Some(entry.def.to_string());
        synonyms.extend(entry.syns.iter().map(|s| s.to_ascii_lowercase()));
        antonyms.extend(entry.ants.iter().map(|a| a.to_ascii_lowercase()));
    } else if let Some(indices) = lex.reverse_syns.get(&q) {
        for &entry_idx in indices {
            let entry = &THESAURUS[entry_idx];
            pos = entry.pos.to_string();
            if definition.is_none() {
                definition = Some(format!("Related to '{}': {}", entry.word, entry.def));
            }
            let head = entry.word.to_string();
            if !synonyms.contains(&head) {
                synonyms.push(head);
            }
            for &s in entry.syns {
                let sl = s.to_ascii_lowercase();
                if sl != q && !synonyms.contains(&sl) {
                    synonyms.push(sl);
                }
            }
            for &a in entry.ants {
                let al = a.to_ascii_lowercase();
                if !antonyms.contains(&al) {
                    antonyms.push(al);
                }
            }
        }
    }

    let mut completions = Vec::new();
    let start_idx = lex.words.partition_point(|w| w.as_str() < q.as_str());
    for w in &lex.words[start_idx..] {
        if !w.starts_with(&q) {
            break;
        }
        if w != &q {
            completions.push(w.clone());
            if completions.len() >= 16 {
                break;
            }
        }
    }

    let target_sig = g2p_rhyme_signature(&q);
    let mut rhymes = Vec::new();
    if !target_sig.is_empty()
        && let Some(bucket) = lex.rhyme_buckets.get(&target_sig)
    {
        for &w_idx in bucket {
            let w = &lex.words[w_idx as usize];
            if w == &q || (w.ends_with(&q) && w.len() > q.len() + 2) {
                continue;
            }
            rhymes.push(w.clone());
            if rhymes.len() >= 36 {
                break;
            }
        }
    }

    if definition.is_none() && lex.words.binary_search(&q).is_ok() {
        definition = Some(format!("English {} ('{}').", pos, q));
    }

    LookupResponse {
        query: q,
        part_of_speech: pos,
        definition,
        synonyms,
        antonyms,
        rhymes,
        completions,
    }
}

/// Grapheme-to-phoneme rhyme nucleus + coda signature handling irregular English orthography,
/// silent consonant clusters (`kn-`, `wr-`, `-mb`, `-bt`, `-alk`, `-igh`, `-ough`), and magic-`e`.
pub fn g2p_rhyme_signature(word: &str) -> String {
    let mut w = word.trim().to_ascii_lowercase();
    if w.len() < 2 {
        return w;
    }

    // 1. Irregular whole-word phonetic rhyme clusters
    match w.as_str() {
        "through" | "blue" | "clue" | "true" | "glue" | "due" | "cue" | "sue" | "shoe"
        | "canoe" | "who" | "do" | "two" | "to" | "you" | "flu" | "blew" | "brew" | "chew"
        | "crew" | "drew" | "flew" | "grew" | "knew" | "new" | "screw" | "stew" | "threw"
        | "view" => return "OO".into(),
        "though" | "although" | "dough" | "furlough" | "go" | "no" | "so" | "foe" | "hoe"
        | "toe" | "woe" | "blow" | "crow" | "flow" | "glow" | "grow" | "know" | "low" | "mow"
        | "row" | "show" | "slow" | "snow" | "stow" | "throw" | "tow" => return "OH".into(),
        "tough" | "rough" | "enough" | "slough" | "bluff" | "buff" | "cuff" | "fluff" | "gruff"
        | "huff" | "muff" | "puff" | "ruff" | "scuff" | "snuff" | "stuff" => return "UF".into(),
        "thought" | "bought" | "brought" | "fought" | "ought" | "sought" | "wrought" | "caught"
        | "fraught" | "naught" | "taught" | "taut" => return "AWT".into(),
        "bough" | "plough" | "plow" | "brow" | "cow" | "how" | "now" | "prow" | "scow" | "sow"
        | "vow" | "wow" | "allow" | "endow" => return "OW".into(),
        "cough" | "trough" | "off" | "scoff" => return "AWF".into(),
        "break" | "steak" => return "AYK".into(),
        "great" => return "AYT".into(),
        "breath" => return "ETH".into(),
        "sweat" | "threat" => return "ET".into(),
        "said" | "bread" | "dread" | "head" | "dead" | "spread" | "thread" | "tread" | "stead" => {
            return "ED".into();
        }
        "blood" | "flood" | "mud" | "bud" | "cud" | "dud" | "spud" | "stud" | "thud" => {
            return "UD".into();
        }
        "love" | "dove" | "glove" | "shove" | "above" => return "UV".into(),
        "done" | "none" | "one" | "son" | "ton" | "won" | "begun" | "fun" | "gun" | "outdone"
        | "pun" | "run" | "shun" | "spun" | "stun" | "sun" | "undone" => return "UN".into(),
        "war" | "four" | "pour" | "soar" | "roar" | "boar" | "oar" | "door" | "floor" => {
            return "OR".into();
        }
        "choir" | "higher" | "liar" | "prior" | "friar" | "briar" | "buyer" | "flyer" => {
            return "IRE".into();
        }
        "climb" | "rhyme" | "thyme" => return "IME".into(),
        "tomb" | "womb" | "loom" | "bloom" | "boom" | "broom" | "doom" | "gloom" | "groom"
        | "plume" | "room" | "zoom" => return "OOM".into(),
        "comb" | "foam" | "home" | "dome" | "gnome" | "loam" | "roam" => return "OME".into(),
        "numb" | "crumb" | "dumb" | "plum" | "plumb" | "sum" | "thumb" | "drum" | "glum"
        | "hum" => return "UM".into(),
        "doubt" | "bout" | "clout" | "drought" | "flout" | "grout" | "out" | "pout" | "rout"
        | "scout" | "shout" | "snout" | "spout" | "sprout" | "stout" | "trout" => {
            return "OWT".into();
        }
        "debt" | "bet" | "fret" | "get" | "jet" | "let" | "met" | "net" | "pet" | "regret"
        | "set" | "upset" | "vet" | "wet" | "yet" => return "ET".into(),
        "height" | "sleight" => return "ITE".into(),
        "eight" | "freight" | "weight" | "straight" => return "AYT".into(),
        _ => {}
    }

    // Strip silent initial consonant pairs
    for prefix in ["kn", "wr", "gn", "ps"] {
        if let Some(rest) = w.strip_prefix(prefix)
            && !rest.is_empty()
        {
            w = format!("{}{}", &prefix[1..], rest);
            break;
        }
    }

    // 2. Multi-character phonetic suffix table (longest first)
    let endings: &[(&str, &str)] = &[
        ("tion", "SHUN"),
        ("sion", "SHUN"),
        ("cian", "SHUN"),
        ("ture", "CHUR"),
        ("sure", "ZHUR"),
        ("ious", "EEUS"),
        ("eous", "EEUS"),
        ("ight", "ITE"),
        ("ite", "ITE"),
        ("yte", "ITE"),
        ("igh", "EYE"),
        ("eigh", "AY"),
        ("alk", "AWK"),
        ("alm", "AHM"),
        ("ound", "OWND"),
        ("own", "OWN"),
        ("one", "ONE"),
        ("oan", "ONE"),
        ("ain", "AYN"),
        ("ane", "AYN"),
        ("ein", "AYN"),
        ("eign", "AYN"),
        ("ine", "INE"),
        ("ign", "INE"),
        ("ind", "IND"),
        ("ime", "IME"),
        ("yme", "IME"),
        ("ake", "AYK"),
        ("ate", "AYT"),
        ("ait", "AYT"),
        ("ade", "AYD"),
        ("aid", "AYD"),
        ("aze", "AYZ"),
        ("ase", "AYS"),
        ("ace", "AYS"),
        ("ice", "ISE"),
        ("ise", "IZE"),
        ("ize", "IZE"),
        ("eak", "EEK"),
        ("eek", "EEK"),
        ("eep", "EEP"),
        ("eap", "EEP"),
        ("eat", "EET"),
        ("eet", "EET"),
        ("ead", "EED"),
        ("eed", "EED"),
        ("eal", "EEL"),
        ("eel", "EEL"),
        ("ean", "EEN"),
        ("een", "EEN"),
        ("eam", "EEM"),
        ("eem", "EEM"),
        ("oor", "OR"),
        ("oar", "OR"),
        ("ore", "OR"),
        ("ire", "IRE"),
        ("oir", "IRE"),
        ("air", "AIR"),
        ("are", "AIR"),
        ("ear", "EER"),
        ("eer", "EER"),
        ("ier", "EER"),
        ("old", "OLD"),
        ("oled", "OLD"),
        ("ould", "OOD"),
        ("ood", "OOD"),
        ("ool", "OOL"),
        ("ule", "OOL"),
        ("oom", "OOM"),
        ("ume", "OOM"),
        ("oon", "OON"),
        ("une", "OON"),
        ("oot", "OOT"),
        ("ute", "OOT"),
        ("art", "ART"),
        ("ark", "ARK"),
        ("arm", "ARM"),
        ("ard", "ARD"),
        ("ass", "ASS"),
        ("ash", "ASH"),
        ("atch", "ACH"),
        ("ack", "AK"),
        ("ock", "OK"),
        ("uck", "UK"),
        ("ick", "IK"),
        ("eck", "EK"),
        ("ay", "AY"),
        ("ey", "EE"),
        ("ee", "EE"),
        ("ea", "EE"),
        ("oo", "OO"),
        ("ew", "OO"),
        ("ue", "OO"),
        ("oy", "OY"),
        ("oi", "OY"),
        ("aw", "AW"),
        ("au", "AW"),
    ];
    for &(suf, norm) in endings {
        if w.ends_with(suf) {
            return norm.to_string();
        }
    }

    // 3. Magic-e VCe pattern (`a_e`, `i_e`, `o_e`, `u_e`)
    let bytes = w.as_bytes();
    if bytes.len() >= 4 && bytes[bytes.len() - 1] == b'e' {
        let c = bytes[bytes.len() - 2] as char;
        let v = bytes[bytes.len() - 3] as char;
        if !is_vowel_char(c) && is_vowel_char(v) {
            let long_v = match v {
                'a' => "AY",
                'e' => "EE",
                'i' | 'y' => "EYE",
                'o' => "OH",
                'u' => "OO",
                _ => "",
            };
            if !long_v.is_empty() {
                let mut c_buf = [0u8; 4];
                let c_str = c.encode_utf8(&mut c_buf);
                return format!("{}{}", long_v, normalize_coda(c_str));
            }
        }
    }

    // 4. General vowel nucleus + normalized consonant coda extraction
    if w.is_ascii() {
        let bytes = w.as_bytes();
        let end_limit = if bytes.len() > 3 && bytes[bytes.len() - 1] == b'e' {
            bytes.len() - 1
        } else {
            bytes.len()
        };
        let mut v_pos = None;
        for i in (0..end_limit).rev() {
            if is_vowel_char(bytes[i] as char) {
                v_pos = Some(i);
                if i > 0 && is_vowel_char(bytes[i - 1] as char) {
                    v_pos = Some(i - 1);
                }
                break;
            }
        }
        return match v_pos {
            Some(idx) => {
                let mut v_end = idx + 1;
                while v_end < end_limit && is_vowel_char(bytes[v_end] as char) {
                    v_end += 1;
                }
                let nucleus = w[idx..v_end].to_ascii_uppercase();
                let coda = normalize_coda(&w[v_end..end_limit]);
                format!("{}{}", nucleus, coda)
            }
            None => w.to_ascii_uppercase(),
        };
    }

    let chars: Vec<char> = w.chars().collect();
    let end_limit = if chars.len() > 3 && *chars.last().unwrap() == 'e' {
        chars.len() - 1
    } else {
        chars.len()
    };

    let mut v_pos = None;
    for i in (0..end_limit).rev() {
        if is_vowel_char(chars[i]) {
            v_pos = Some(i);
            if i > 0 && is_vowel_char(chars[i - 1]) {
                v_pos = Some(i - 1);
            }
            break;
        }
    }
    match v_pos {
        Some(idx) => {
            let mut v_end = idx + 1;
            while v_end < end_limit && is_vowel_char(chars[v_end]) {
                v_end += 1;
            }
            let nucleus: String = chars[idx..v_end].iter().collect();
            let coda: String = chars[v_end..end_limit].iter().collect();
            format!("{}{}", nucleus.to_ascii_uppercase(), normalize_coda(&coda))
        }
        None => w.to_ascii_uppercase(),
    }
}

fn is_vowel_char(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn normalize_coda(coda: &str) -> String {
    match coda {
        "ck" | "k" | "c" | "q" => "K".into(),
        "tch" | "ch" => "CH".into(),
        "dge" | "ge" => "J".into(),
        "ph" | "ff" | "f" => "F".into(),
        "ss" | "s" | "ce" => "S".into(),
        "zz" | "z" | "ze" => "Z".into(),
        "ll" | "l" => "L".into(),
        "tt" | "t" => "T".into(),
        "dd" | "d" => "D".into(),
        "nn" | "n" => "N".into(),
        "mm" | "m" | "mb" => "M".into(),
        "pp" | "p" => "P".into(),
        "bb" | "b" => "B".into(),
        "gg" | "g" => "G".into(),
        other => other.to_ascii_uppercase(),
    }
}

const NON_ADVERB_LY: &[&str] = &[
    "family",
    "only",
    "early",
    "belly",
    "rally",
    "tally",
    "ally",
    "bully",
    "holy",
    "ugly",
    "lonely",
    "friendly",
    "likely",
    "lovely",
    "silly",
    "supply",
    "reply",
    "apply",
    "fly",
    "july",
    "anomaly",
    "italy",
    "lily",
    "folly",
    "jolly",
    "molly",
    "holly",
    "melancholy",
    "monopoly",
];

const WEAK_VERBS: &[&str] = &[
    "am", "is", "are", "was", "were", "be", "been", "being", "seem", "seems", "seemed", "feel",
    "feels", "felt", "start", "starts", "started", "begin", "begins", "began", "try", "tries",
    "tried", "have", "has", "had", "do", "does", "did", "go", "goes", "went", "get", "gets", "got",
];

const COMMON_VERBS: &[&str] = &[
    "run",
    "runs",
    "walk",
    "walks",
    "look",
    "looks",
    "stare",
    "stares",
    "turn",
    "turns",
    "open",
    "opens",
    "close",
    "closes",
    "pull",
    "pulls",
    "push",
    "pushes",
    "grab",
    "grabs",
    "hold",
    "holds",
    "drop",
    "drops",
    "cut",
    "cuts",
    "break",
    "breaks",
    "watch",
    "watches",
    "stand",
    "stands",
    "sit",
    "sits",
    "speak",
    "speaks",
    "whisper",
    "whispers",
    "shout",
    "shouts",
    "reach",
    "reaches",
    "step",
    "steps",
    "enter",
    "enters",
    "leave",
    "leaves",
    "fall",
    "falls",
    "rise",
    "rises",
    "burn",
    "burns",
    "shine",
    "shines",
    "slice",
    "slices",
    "trace",
    "traces",
    "warm",
    "warms",
    "set",
    "sets",
    "slosh",
    "sloshes",
    "shear",
    "shears",
    "creep",
    "creeps",
    "cast",
    "casts",
    "fracture",
    "fractures",
    "repeat",
    "repeats",
    "vibrate",
    "vibrates",
    "race",
    "races",
    "drive",
    "drives",
    "shoot",
    "shoots",
    "fight",
    "fights",
    "smile",
    "smiles",
    "frown",
    "frowns",
    "call",
    "calls",
    "play",
    "plays",
    "work",
    "works",
    "light",
    "lights",
    "sound",
    "sounds",
];

const COMMON_ADJECTIVES: &[&str] = &[
    "cold", "dark", "bright", "pale", "red", "blue", "green", "white", "black", "amber", "violet",
    "sharp", "low", "high", "deep", "ancient", "thick", "thin", "lone", "endless", "circular",
    "tin", "orange", "metallic", "silent", "quiet", "loud", "empty", "full", "dead", "live", "wet",
    "dry", "heavy", "light", "broken", "open", "closed", "warm", "hot", "long", "short", "hard",
    "fast", "slow", "clear", "still", "sudden", "faint", "bleak", "grim",
];

/// Words that frequently act as BOTH nouns and verbs/adjectives depending on surrounding syntax.
const NOUN_VERB_HOMOGRAPHS: &[&str] = &[
    "watch", "watches", "light", "lights", "run", "runs", "cut", "cuts", "break", "breaks", "look",
    "looks", "sound", "sounds", "turn", "turns", "step", "steps", "hold", "holds", "drop", "drops",
    "call", "calls", "walk", "walks", "drive", "drives", "fight", "fights", "smile", "smiles",
    "frown", "frowns", "whisper", "whispers", "shout", "shouts", "fall", "falls", "rise", "rises",
    "burn", "burns", "shine", "shines", "slice", "slices", "play", "plays", "work", "works",
    "race", "races", "cast", "casts", "set", "sets", "stare", "stares", "reach", "reaches", "pull",
    "pulls", "push", "pushes", "grab", "grabs",
];

const ADJECTIVE_NOUN_HOMOGRAPHS: &[&str] = &[
    "light", "dark", "cold", "warm", "quiet", "silent", "clear", "open", "close", "still", "hard",
    "fast", "slow", "deep", "low", "high", "dead", "empty", "orange", "amber", "violet", "blue",
    "red", "green", "white", "black",
];

const DETERMINERS: &[&str] = &[
    "the", "a", "an", "this", "that", "these", "those", "my", "your", "his", "her", "its", "our",
    "their", "every", "each", "some", "any", "no", "another", "one", "two", "three",
];

const PREPOSITIONS: &[&str] = &[
    "in", "on", "at", "into", "from", "of", "with", "without", "under", "over", "through", "by",
    "for", "across", "behind", "beneath", "toward", "towards", "around", "inside", "outside",
    "near", "against", "between", "upon",
];

const SUBJECT_PRONOUNS: &[&str] = &["i", "you", "he", "she", "we", "they", "who"];

const MODALS_AND_AUX: &[&str] = &[
    "will",
    "would",
    "can",
    "could",
    "shall",
    "should",
    "may",
    "might",
    "must",
    "do",
    "does",
    "did",
    "don't",
    "doesn't",
    "didn't",
    "won't",
    "can't",
    "couldn't",
    "wouldn't",
    "shouldn't",
    "let's",
    "please",
];

const STOPWORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "but", "in", "on", "at", "to", "for", "of", "with", "by",
    "from", "up", "down", "into", "over", "under", "across", "through", "beneath", "toward",
    "around", "as", "if", "that", "this", "these", "those", "it", "its", "he", "him", "his", "she",
    "her", "hers", "they", "them", "their", "we", "us", "our", "you", "your", "i", "me", "my",
    "who", "what", "where", "when", "why", "how", "not", "no", "then", "than", "out",
];

const FLAG_STOPWORD: u16 = 1 << 0;
const FLAG_MODAL: u16 = 1 << 1;
const FLAG_WEAK_VERB: u16 = 1 << 2;
const FLAG_NON_ADV_LY: u16 = 1 << 3;
const FLAG_DET: u16 = 1 << 4;
const FLAG_PREP: u16 = 1 << 5;
const FLAG_SUBJ_PRON: u16 = 1 << 6;
const FLAG_COMMON_VERB: u16 = 1 << 7;
const FLAG_COMMON_ADJ: u16 = 1 << 8;
const FLAG_NV_HOMO: u16 = 1 << 9;
const FLAG_AN_HOMO: u16 = 1 << 10;
const FLAG_LEX_ADV: u16 = 1 << 11;
const FLAG_CLAUSE_OBJ: u16 = 1 << 12;
const FLAG_IS_TO: u16 = 1 << 13;

const LEXICAL_ADVERBS: &[&str] = &[
    "very", "quite", "rather", "almost", "always", "never", "already", "just", "too", "suddenly",
];

const CLAUSE_OBJECTS: &[&str] = &[
    "to", "him", "her", "it", "them", "me", "us", "out", "up", "down",
];

/// Precomputed `O(1)` bitmask lexicon replacing 14 linear slice scans per word.
fn pos_lexicon_flags() -> &'static HashMap<&'static str, u16> {
    static MAP: OnceLock<HashMap<&'static str, u16>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m: HashMap<&'static str, u16> = HashMap::with_capacity(512);
        let mut add = |words: &'static [&'static str], bit: u16| {
            for &w in words {
                *m.entry(w).or_insert(0) |= bit;
            }
        };
        add(STOPWORDS, FLAG_STOPWORD);
        add(MODALS_AND_AUX, FLAG_MODAL);
        add(WEAK_VERBS, FLAG_WEAK_VERB);
        add(NON_ADVERB_LY, FLAG_NON_ADV_LY);
        add(DETERMINERS, FLAG_DET);
        add(PREPOSITIONS, FLAG_PREP);
        add(SUBJECT_PRONOUNS, FLAG_SUBJ_PRON);
        add(COMMON_VERBS, FLAG_COMMON_VERB);
        add(COMMON_ADJECTIVES, FLAG_COMMON_ADJ);
        add(NOUN_VERB_HOMOGRAPHS, FLAG_NV_HOMO);
        add(ADJECTIVE_NOUN_HOMOGRAPHS, FLAG_AN_HOMO);
        add(LEXICAL_ADVERBS, FLAG_LEX_ADV);
        add(CLAUSE_OBJECTS, FLAG_CLAUSE_OBJ);
        *m.entry("to").or_insert(0) |= FLAG_IS_TO;
        m
    })
}

#[inline]
fn word_flags(lower: &str) -> u16 {
    pos_lexicon_flags().get(lower).copied().unwrap_or(0)
}

#[inline]
fn is_adverb_with_flags(lower: &str, flags: u16) -> bool {
    (flags & FLAG_LEX_ADV) != 0
        || (lower.len() > 4 && lower.ends_with("ly") && (flags & FLAG_NON_ADV_LY) == 0)
}

#[inline]
fn is_lexical_adjective_with_flags(lower: &str, flags: u16) -> bool {
    (flags & FLAG_COMMON_ADJ) != 0
        || (lower.len() > 5
            && (lower.ends_with("ous")
                || lower.ends_with("ful")
                || lower.ends_with("less")
                || lower.ends_with("ive")
                || lower.ends_with("able")
                || lower.ends_with("ible")
                || lower.ends_with("ic")))
}

#[inline]
fn classify_pos_word_with_flags(lower: &str, flags: u16, all_alpha: bool) -> &'static str {
    if (flags & (FLAG_STOPWORD | FLAG_MODAL)) != 0 {
        return "other";
    }
    if (flags & FLAG_WEAK_VERB) != 0 {
        return "weak_verb";
    }
    if is_adverb_with_flags(lower, flags) {
        return "adverb";
    }
    if (flags & FLAG_COMMON_VERB) != 0
        || (lower.len() > 5
            && (lower.ends_with("ing") || lower.ends_with("ed") || lower.ends_with("ize")))
    {
        return "verb";
    }
    if is_lexical_adjective_with_flags(lower, flags) {
        return "adjective";
    }
    if lower.len() >= 3 && all_alpha {
        return "noun";
    }
    "other"
}

pub fn classify_pos_word(lower: &str) -> &'static str {
    let flags = word_flags(lower);
    let all_alpha = lower.chars().all(char::is_alphabetic);
    classify_pos_word_with_flags(lower, flags, all_alpha)
}

#[derive(Clone, Copy)]
struct PosWindow<'a> {
    prev_pos: Option<&'a str>,
    prev_flags: u16,
    next_flags: Option<u16>,
    at_clause_start: bool,
}

#[inline]
fn classify_pos_with_flags(
    win: PosWindow<'_>,
    lower: &str,
    flags: u16,
    all_alpha: bool,
) -> &'static str {
    if (flags & (FLAG_STOPWORD | FLAG_MODAL)) != 0 {
        return "other";
    }
    if (flags & FLAG_WEAK_VERB) != 0 {
        return "weak_verb";
    }
    if is_adverb_with_flags(lower, flags) {
        return "adverb";
    }

    let prev_is_np_prefix =
        (win.prev_flags & (FLAG_DET | FLAG_PREP)) != 0 || win.prev_pos == Some("adjective");
    let next_is_content_noun_candidate = win
        .next_flags
        .is_some_and(|nf| (nf & (FLAG_STOPWORD | FLAG_PREP | FLAG_MODAL | FLAG_WEAK_VERB)) == 0);

    // 1. Inside a noun phrase (`the ...`, `a ...`, `his ...`, `into ...`, or after an adjective):
    if prev_is_np_prefix {
        if next_is_content_noun_candidate
            && (is_lexical_adjective_with_flags(lower, flags)
                || (flags & FLAG_AN_HOMO) != 0
                || (lower.len() > 4 && (lower.ends_with("ed") || lower.ends_with("en"))))
        {
            return "adjective";
        }
        if (flags & (FLAG_NV_HOMO | FLAG_AN_HOMO)) != 0 {
            return "noun";
        }
    }

    // 2. Verb context: infinitive `to <verb>`, modal/auxiliary, subject pronoun, or preceding adverb.
    if ((win.prev_flags & (FLAG_IS_TO | FLAG_MODAL | FLAG_SUBJ_PRON)) != 0
        || win.prev_pos == Some("adverb"))
        && (flags & (FLAG_NV_HOMO | FLAG_COMMON_VERB)) != 0
    {
        return "verb";
    }

    // 3. Clause-initial imperative verb before determiner/object/preposition ("Watch the broken watch").
    if win.at_clause_start
        && win
            .next_flags
            .is_some_and(|nf| (nf & (FLAG_DET | FLAG_PREP | FLAG_CLAUSE_OBJ)) != 0)
        && (flags & (FLAG_NV_HOMO | FLAG_COMMON_VERB)) != 0
    {
        return "verb";
    }

    // 4. Fallback lexical classification
    classify_pos_word_with_flags(lower, flags, all_alpha)
}

/// Context-sensitive POS disambiguator resolving English homographs (e.g. "Watch the broken watch",
/// "into the cold light", "she turns to light the lamp") using local syntactic window rules.
pub fn classify_pos_in_context(
    prev_pos: Option<&str>,
    prev_word: Option<&str>,
    lower: &str,
    next_word: Option<&str>,
    at_clause_start: bool,
) -> &'static str {
    let flags = word_flags(lower);
    let all_alpha = lower.chars().all(char::is_alphabetic);
    let win = PosWindow {
        prev_pos,
        prev_flags: prev_word.map_or(0, word_flags),
        next_flags: next_word.filter(|s| !s.is_empty()).map(word_flags),
        at_clause_start,
    };
    classify_pos_with_flags(win, lower, flags, all_alpha)
}

/// Zero-copy token span walker avoiding per-word `String` heap allocations during grammar analysis.
fn visit_tagged_tokens<F>(text: &str, mut visitor: F)
where
    F: FnMut(&str, &str, &'static str),
{
    #[derive(Clone, Copy)]
    struct TokenSpan {
        start: usize,
        end: usize,
        lower_start: usize,
        lower_end: usize,
        flags: u16,
        all_alpha: bool,
        clause_start: bool,
    }

    let lex = pos_lexicon_flags();
    let mut spans: Vec<TokenSpan> = Vec::with_capacity(text.len() / 5 + 8);
    let mut lower_arena = String::with_capacity(text.len());
    let mut tok_start: Option<usize> = None;
    let mut at_clause_start = true;

    let push_span = |raw_slice: &str,
                     byte_start: usize,
                     clause_start: &mut bool,
                     lower_arena: &mut String,
                     spans: &mut Vec<TokenSpan>| {
        let trimmed = raw_slice.trim_matches('\'');
        if trimmed.len() < 2
            && !trimmed.eq_ignore_ascii_case("a")
            && !trimmed.eq_ignore_ascii_case("i")
        {
            return;
        }
        let lead_trim = raw_slice.len() - raw_slice.trim_start_matches('\'').len();
        let start = byte_start + lead_trim;
        let end = start + trimmed.len();
        let lower_start = lower_arena.len();
        let mut all_alpha = true;
        for c in trimmed.chars() {
            if !c.is_alphabetic() {
                all_alpha = false;
            }
            lower_arena.push(c.to_ascii_lowercase());
        }
        let lower_end = lower_arena.len();
        let flags = lex
            .get(&lower_arena[lower_start..lower_end])
            .copied()
            .unwrap_or(0);
        spans.push(TokenSpan {
            start,
            end,
            lower_start,
            lower_end,
            flags,
            all_alpha,
            clause_start: *clause_start,
        });
        *clause_start = false;
    };

    for (idx, ch) in text.char_indices() {
        if ch.is_alphabetic() || (ch == '\'' && tok_start.is_some()) {
            if tok_start.is_none() {
                tok_start = Some(idx);
            }
        } else {
            if let Some(st) = tok_start.take() {
                push_span(
                    &text[st..idx],
                    st,
                    &mut at_clause_start,
                    &mut lower_arena,
                    &mut spans,
                );
            }
            if matches!(ch, '.' | '!' | '?' | '\n' | ';' | ':' | '—') {
                at_clause_start = true;
            }
        }
    }
    if let Some(st) = tok_start {
        push_span(
            &text[st..],
            st,
            &mut at_clause_start,
            &mut lower_arena,
            &mut spans,
        );
    }

    let mut prev_pos: Option<&'static str> = None;
    for i in 0..spans.len() {
        let sp = spans[i];
        let prev_flags = if i > 0 && !sp.clause_start {
            spans[i - 1].flags
        } else {
            0
        };
        if sp.clause_start {
            prev_pos = None;
        }
        let lower = &lower_arena[sp.lower_start..sp.lower_end];
        let win = PosWindow {
            prev_pos,
            prev_flags,
            next_flags: spans.get(i + 1).map(|nxt| nxt.flags),
            at_clause_start: sp.clause_start,
        };
        let pos = classify_pos_with_flags(win, lower, sp.flags, sp.all_alpha);
        let orig = &text[sp.start..sp.end];
        if orig.len() >= 2 {
            visitor(orig, lower, pos);
        }
        prev_pos = Some(pos);
    }
}

/// Tag all alphabetic tokens in `text` with context-disambiguated parts of speech.
pub fn tag_tokens_in_context(text: &str) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    visit_tagged_tokens(text, |orig, _lower, pos| {
        out.push((orig.to_string(), pos));
    });
    out
}

/// Analyze context-disambiguated parts-of-speech distribution and top overused adverbs/weak verbs.
pub fn analyze_grammar(text: &str) -> GrammarReport {
    let mut total_words = 0usize;
    let mut adverb_count = 0usize;
    let mut adjective_count = 0usize;
    let mut verb_count = 0usize;
    let mut weak_verb_count = 0usize;
    let mut noun_count = 0usize;

    let mut adv_freq: HashMap<String, usize> = HashMap::new();
    let mut weak_freq: HashMap<String, usize> = HashMap::new();

    let bump_freq = |map: &mut HashMap<String, usize>, key: &str| {
        if let Some(cnt) = map.get_mut(key) {
            *cnt += 1;
        } else {
            map.insert(key.to_string(), 1);
        }
    };

    visit_tagged_tokens(text, |_orig, lower, pos| {
        total_words += 1;
        match pos {
            "adverb" => {
                adverb_count += 1;
                bump_freq(&mut adv_freq, lower);
            }
            "weak_verb" => {
                weak_verb_count += 1;
                verb_count += 1;
                bump_freq(&mut weak_freq, lower);
            }
            "verb" => verb_count += 1,
            "adjective" => adjective_count += 1,
            "noun" => noun_count += 1,
            _ => {}
        }
    });

    let mut top_adverbs: Vec<(String, usize)> = adv_freq.into_iter().collect();
    top_adverbs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_adverbs.truncate(12);

    let mut top_weak_verbs: Vec<(String, usize)> = weak_freq.into_iter().collect();
    top_weak_verbs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_weak_verbs.truncate(12);

    GrammarReport {
        total_words,
        adverb_count,
        adjective_count,
        verb_count,
        weak_verb_count,
        noun_count,
        top_adverbs,
        top_weak_verbs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_lookup_returns_synonyms_definitions_and_rhymes() {
        let walk = lookup_word("walk");
        assert!(walk.synonyms.contains(&"stride".to_string()));
        assert!(walk.definition.is_some());
        assert!(walk.rhymes.contains(&"talk".to_string()));

        let sprint = lookup_word("sprint");
        assert!(
            sprint.synonyms.contains(&"run".to_string())
                || sprint.synonyms.contains(&"dash".to_string())
        );

        let night = lookup_word("night");
        assert!(night.rhymes.contains(&"light".to_string()));
        assert!(night.rhymes.contains(&"bright".to_string()));

        // Irregular phonetic rhymes ("through" -> "blue"/"true", "time" -> "climb"/"rhyme")
        let through = lookup_word("through");
        assert!(through.rhymes.contains(&"blue".to_string()));
        let time = lookup_word("time");
        assert!(time.rhymes.contains(&"climb".to_string()));
    }

    #[test]
    fn context_sensitive_pos_disambiguates_homographs() {
        let tagged = tag_tokens_in_context("Watch the broken watch in the cold light.");
        let map: Vec<(&str, &str)> = tagged.iter().map(|(w, p)| (w.as_str(), *p)).collect();
        assert!(map.contains(&("Watch", "verb")));
        assert!(map.contains(&("broken", "adjective")));
        assert!(map.contains(&("watch", "noun")));
        assert!(map.contains(&("cold", "adjective")));
        assert!(map.contains(&("light", "noun")));
    }

    #[test]
    fn grammar_analyzer_counts_adverbs_and_weak_verbs() {
        let rep =
            analyze_grammar("She quietly walked into the dark room and was suddenly terrified.");
        assert!(rep.adverb_count >= 2);
        assert!(rep.weak_verb_count >= 1);
    }
}
