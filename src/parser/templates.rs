use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ScriptTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub content: &'static str,
}

pub fn builtin_templates() -> Vec<ScriptTemplate> {
    vec![
        ScriptTemplate {
            id: "feature-film",
            name: "The Glass Horizon (Feature Film)",
            category: "Movie",
            description: "Theatrical feature opening with title page, Act/Scene outline synopses, parentheticals, dual dialogue, and transitions.",
            content: FEATURE_FILM_TEMPLATE,
        },
        ScriptTemplate {
            id: "tv-drama-pilot",
            name: "Meridian — 1x01 \"Cold Start\" (TV Drama)",
            category: "Series",
            description: "One-hour drama series pilot structured with Teaser, Act breaks (===), numbered scenes, and writer notes.",
            content: TV_DRAMA_TEMPLATE,
        },
        ScriptTemplate {
            id: "half-hour-sitcom",
            name: "Late Checkout — 1x01 (Half-Hour Comedy)",
            category: "Series",
            description: "Fast-paced comedy series with Cold Open, Act One, ensemble banter, and overlapping dual dialogue.",
            content: SITCOM_TEMPLATE,
        },
        ScriptTemplate {
            id: "fountain-reference",
            name: "Strict Fountain 1.1 Complete Guide",
            category: "Reference",
            description: "Interactive showcase of every strict Fountain 1.1 element including forced cues, lyrics, centered text, notes, and boneyards.",
            content: FOUNTAIN_REFERENCE_TEMPLATE,
        },
        ScriptTemplate {
            id: "series-treatment",
            name: "The Glass Horizon — Pitch Treatment",
            category: "Treatment",
            description: "Prose film/series pitch treatment laid out in clean Helvetica typography (use Treatment or Pitch Deck format).",
            content: TREATMENT_TEMPLATE,
        },
        ScriptTemplate {
            id: "novel-manuscript",
            name: "The North Sea — Novel / Manuscript",
            category: "Prose",
            description: "Multi-chapter prose manuscript supporting typeset Times-Roman Novel galley or double-spaced Courier Literary Manuscript.",
            content: NOVEL_TEMPLATE,
        },
    ]
}

pub const FEATURE_FILM_TEMPLATE: &str = r#"Title:
    _**THE GLASS HORIZON**_
Credit: Written by
Author: Clara Moreau
Draft date: First Draft - December 2026
Contact:
    Horizon Pictures
    Los Angeles, CA

# Act I
= Dr. Nadia Rostova discovers a structured pulse echoing beneath the Ross Ice Shelf.

> FADE IN:

EXT. ROSS ICE SHELF - ANTARCTICA - DAWN

Endless white. Katabatic wind shears across blue glacier ice toward a lone geodesic dome anchored to bedrock.

[[Establish absolute isolation before cutting inside — keep wind low in the mix]]

INT. LISTENING STATION - MAIN CONSOLE - CONTINUOUS

Frost creeps up the inner rim of a circular porthole.

NADIA ROSTOVA (38), eyes rimmed red from thirty-six hours awake, warms her fingers around a tin mug. Three spectrogram monitors cast pale green bars across her face.

A sharp **1.42 GHz spike** fractures the baseline.

Nadia sets the mug down. Coffee sloshes over the rim.

NADIA
(into headset)
Tomas. Wake up. You left the calibration loop running on Array Four.

INTERCOM / TOMAS (V.O.)
Array Four's been disconnected since Tuesday, Nadia. Storm snapped the lead cable.

Nadia stares at the live telemetry feed. The pulse repeats — **three short, two long, one prime**.

NADIA
Then what am I listening to?

## Sequence: The Ice Core Vault
= Tomas joins Nadia in the sub-surface core room to trace the transponder cable.

INT. SUB-ICE CABLE TUNNEL - MOMENTS LATER

Headlamps slice through hanging ice crystals. TOMAS VEGA (42), parka half-zipped over thermal flannel, traces a thick orange conduit buried directly into ancient blue ice.

TOMAS
Look at the melt ring around the jacket. That cable isn't receiving a signal—
  
It's _carrying heat_ from below.

NADIA
How deep does that borehole go?

TOMAS
Officially? Twelve hundred meters.
(beat; tapping the steel casing)
Unofficially, the winch ran out of spool at four thousand.

A low metallic HUM vibrates through the catwalk grating beneath their boots.

NADIA
Shut off the main breaker!

TOMAS ^
I didn't touch the breaker!

SMASH CUT TO:

EXT. ROSS ICE SHELF - CONTINUOUS

From high above the dome: a Hairline Fracture — glowing faint amber from deep below — races three miles across the ice sheet in total silence.

> FADE TO BLACK.
"#;

pub const TV_DRAMA_TEMPLATE: &str = r#"Title:
    _**MERIDIAN**_
    "Cold Start" (Pilot - 1x01)
Credit: Created by
Author: Julian Park
Source: Original Drama Series
Draft date: Pilot Shooting Draft
Contact:
    Stage 9 Television

# Teaser
= A blackout hits Manhattan's financial grid for exactly eleven seconds — and every clock comes back three minutes ahead.

> FADE IN:

INT. NYISO GRID CONTROL ROOM - NIGHT #1#
= System operators watch voltage drop in a pattern that defies physical load shedding.

Forty curved wall displays map the Eastern Interconnection in crisp amber lines.

MARA CHEN (34), Chief Grid Dispatcher, walks the aisle with a tablet tucked under her arm.

OPERATOR COLE
Sector Seven transformer temp steady. Night load's dropping right on curve.

MARA
Keep Reserve Plant Ravenswood spinning until midnight. Forecast still shows a coastal squall.

Suddenly — every amber line on the eastern wall blinks **VIOLET**, then pitch black.

[[SFX: Not an alarm — total absence of 60Hz room hum]]

MARA (CONT'D)
(calm, automatic)
Report. Battery bus status?

OPERATOR COLE
Dead. Even the isolated UPS racks—

Eleven seconds pass. Every screen snaps back online at once.

Mara glances at the atomic master clock above the glass: **23:44:00**. She checks her mechanical wristwatch: **23:41:00**.

MARA
Cole. Read me the GPS time-sync checksum.

OPERATOR COLE
(pale)
It matches Tokyo, London, and Frankfurt. Mara... we didn't jump ahead. Everybody else lost three minutes.

> END OF TEASER

===

# Act One
= Federal investigator Devlin arrives at the substation before Mara even files an outage report.

EXT. EAST RIVER SUBSTATION - NIGHT #2#
= Devlin waits outside the perimeter gate in the rain.

Rain needles the chain-link fence. Emergency strobes paint wet asphalt red and blue.

AGENT DEVLIN (45), trench coat soaked dark at the shoulders, holds a badge against the security camera lens.

DEVLIN
Tell Ms. Chen I brought the turbine logs from 2019. She'll open the gate.

CUT TO:

INT. NYISO GRID CONTROL ROOM - CORRIDOR - NIGHT #3#

Mara watches Devlin's live feed on her phone, jaw tight.

MARA
(under her breath)
Nobody outside three people knew there _were_ logs from 2019.

/* Optional trim if Pilot runs over 56 pages:
SECURITY GUARD (V.O.)
Want me to send him back to Foley Square?
*/
"#;

pub const SITCOM_TEMPLATE: &str = r#"Title:
    _**LATE CHECKOUT**_
    "Lobby Politics" (1x01)
Credit: Written by
Author: Samira Patel & Leo Vance
Draft date: Table Read Draft

# Cold Open
= The boutique hotel's "smart" check-in kiosk develops opinions about guests' luggage.

INT. HOTEL VERDANT - LOBBY - DAY

Mid-century velvet meets exposed brick that cost way too much to expose.

ARTHUR (50s, general manager, posture of a butler guarding Crown Jewels) polishes an iPad kiosk while ZOE (26, night auditor still here at noon) sips iced espresso.

ZOE
You know wiping the glass won't stop the AI concierge from roasting guests, right?

ARTHUR
It isn't *roasting* anyone. The vendor assured me "Warm European Candor" was a hospitality setting.

A GUEST IN CARGO SHORTS wheels a beat-up duffel up to the pedestal.

@KIOSK-AI (V.O.)
Welcome to Hotel Verdant. Based on your zipper tension, may I recommend our reinforced freight elevator?

ARTHUR
(lunging for the power cord)
Welcome! What the screen meant was—

ZOE ^
Honestly let it cook, Arthur.

> SMASH TO MAIN TITLES.

===

# Act One
= Health inspector rumors force Arthur and Zoe into an uneasy truce.

INT. HOTEL VERDANT - BACK OFFICE - DAY

A whiteboard reads: **VIP WEEKEND — ZERO INCIDENTS**. Someone has crossed out ZERO and written _STATISTICALLY UNLIKELY_.

ARTHUR
The regional owner arrives at four. Everything must radiate effortless calm.

ZOE
The espresso machine just hissed in Morse code and quit.

ARTHUR
(deep inhale)
Effortless. Lukewarm. Calm.
"#;

pub const FOUNTAIN_REFERENCE_TEMPLATE: &str = r#"Title:
    _**STRICT FOUNTAIN 1.1**_
    Syntax & Formatting Reference
Credit: Compiled for
Author: md2script Studio
Draft date: Specification v1.1

# Section 1: Slugs, Action & Emphasis
= Sections (#) and Synopses (=) organize your outline without cluttering the printed PDF.

> FADE IN:

INT. WRITER'S ROOM - DAY #1#

Standard scene headings begin with **INT.**, **EXT.**, **EST.**, or **I/E.** after a blank line. Wrap optional `#1#` hashes at the end for explicit scene numbers.

.MONTAGE - FOUNTAIN POWERS #1A#

Prefix a line with a single period `.` to force a custom Scene Heading! Meanwhile, lines beginning with multiple periods...
...stay normal Action paragraphs automatically.

Inline emphasis supports *italics*, **bold**, ***bold italics***, and _underlining_, plus combinations like _**bold underlined**_. Escape literal markers with backslashes: \*not italic\*.

!INT. THIS LINE IS FORCED ACTION — NOT A SCENE HEADING

> CENTERED TEXT USES BRACKETS <

# Section 2: Characters, Dual Dialogue & Lyrics
= Demonstrates standard cues, forced mixed-case names, two-space pauses, and dual dialogue.

WRITER
Uppercase names after a blank line become Character cues.
(quietly)
Lines in parentheses become parentheticals.
  
A line with two spaces inserts an intentional blank pause inside one speech block!

@McCLANE (O.S.)
Prefix mixed-case names like `@McCLANE` with an at-sign to force a Character cue.

WRITER
Simultaneous overlapping speech?

@McCLANE ^
Add a caret `^` after the second character!

~Sing a lyric line by starting with a tilde...
~Always rendered in crisp screenplay italics.

[[Writer notes inside double brackets appear in your Structure Outline & Notes list, never on the printed PDF.]]

/*
Boneyard blocks wrap cut scenes or scratch notes across multiple lines
and are completely ignored during parsing and PDF export.
*/

CUT TO:

> FADE OUT.

===

> _**THE END**_ <
"#;

pub const TREATMENT_TEMPLATE: &str = r#"Title:
    _**THE GLASS HORIZON**_
    Feature Film Treatment
Credit: Treatment by
Author: Clara Moreau
Draft date: December 2026

# Logline

Four kilometers beneath the Ross Ice Shelf, a lone glaciologist intercepts an engineered radio pulse rising from liquid water that has been sealed from the atmosphere for fourteen million years.

# Act One — The Pulse

At a skeletal summer listening post on the edge of the Antarctic plateau, **Dr. Nadia Rostova** spends the final days before winter evacuation cataloguing seismic noise. When a storm severs Array Four, the array continues reporting — not random static, but a repeating prime-number cadence accompanied by anomalous thermal rise along a forgotten deep-bore cable.

She wakes chief engineer **Tomas Vega**, who admits the original drilling consortium ran out of winch at four thousand meters and sealed the casing without filing a core log.

# Act Two — Below the Shelf

Lowering an optical bathysonde down the melting conduit, Nadia and Tomas pierce the basal ice into a sunless sub-glacial sea warmed by hydrothermal vents — and illuminated by geometric lattices of bioluminescent mineral glass.
"#;

pub const NOVEL_TEMPLATE: &str = r#"Title:
    _**THE NORTH SEA**_
Credit: A Novel by
Author: Clara Moreau
Draft date: First Galley

# Chapter One

The fog rolled inland over the slate harbor before the trawlers had even cleared the breakwater, swallowing the red channel lanterns one by one until only the bell buoy remained to mark the bar.

Elena stood on the wet stone of the quay with the decoded weather tape folded twice inside her wool coat pocket. Nobody in Lerwick believed a supply vessel could vanish between two radar sweeps without firing an EPIRB, yet the sea in front of her lay flat as pewter.

"You're out early," called Harbourmaster Vance from the steps of the pilot house, his breath pluming white in the salt air. "Or you haven't slept at all."

# Chapter Two

By nine o'clock the admiralty chart covered every inch of the oak table in the back room. Three pencil crosses marked the last reported drift of the *Northern Star*, forming a line as straight as a ruler toward the Norwegian trench.
"#;
