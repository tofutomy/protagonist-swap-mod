//! "A lead wears": a lead (Lucia or Jason) stays who they are (model, animations, phone, story
//! state) and is dressed in another character's look. Ported from the Vicky mod's
//! `playermodel.rs` (alpha 3.2), the part the released mod uses, and widened from "Lucia wears
//! cs_vicki" to either lead and any character of `settings::roster`. Game build 1.0.2.1;
//! addresses are offsets from the image's base (RVAs from the preferred base 0x140000000).
//!
//! Wherever a ped of a lead's model is dressed (`+0x2778520` dresses one that exists,
//! `+0xdc3fb0` builds one dressed), the appearance handed over is replaced by the other
//! character's look. The look's files are asked for with `+0x5bafa20`, again in every session.
//! A change of the character, of the look, or of the mod on/off asks the game to dress the
//! player at once through `+0x19e4e60`; that happens on the game's own thread, in the
//! every-frame hook.
//!
//! The wardrobe switch of each lead lets the game's own composed outfits through, but never
//! one with no body in it (the guard in `worn`). Lucia's only, as in the Vicky mod: AUTO (an
//! outfit with her own body is replaced), and the way back when the mod is off (a composed
//! outfit that holds none of her own body is replaced by her own default look). For Jason
//! nothing is done when he wears no character.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::hook::{self, Patch, Regs};
use crate::mem;
use crate::settings::{self, Wardrobe};

fn say(text: std::fmt::Arguments) {
    crate::log(&text.to_string());
}

/// Where the game keeps its models: a key-to-number map and the models' records.
const MAP_COUNT: usize = 0x076d_5cd4;
const MAP_BUCKETS: usize = 0x076d_5cd8;
const IN_USE: usize = 0x076d_5cc0;
const RECORDS: usize = 0x076d_5c98;
const STRIDE: usize = 0x076d_5ca0;
const BUCKET: usize = 0x58;
const NO_MODEL: u32 = 0x3f_ffff;

const LOCAL_PLAYER: usize = 0x0ab5_6e38;
/// The make-the-player routine: `push rsi; push rdi; push rbx; sub rsp, 0x1c0`.
const CREATE_PLAYER: usize = 0x0267_38d0;
const CREATE_PLAYER_PROLOGUE: [u8; 10] = [0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xC0, 0x01, 0x00, 0x00];
const APPLY_OUTFIT: usize = 0x0277_8520;
const APPLY_OUTFIT_PROLOGUE: [u8; 19] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x08, 0x01, 0x00, 0x00];
const BUILD_PED: usize = 0x00dc_3fb0;
const BUILD_PED_PROLOGUE: [u8; 14] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x60];
/// The call of the dress routine in the game's wrapper `+0x19e4e60`.
const WRAPPER_DRESS_SITE: usize = 0x019e_4ec8;
/// The game's every-frame removal of peds: `call +0xc4ce10` at `+0x21f1fe4`.
const EVERY_FRAME_SITE: usize = 0x021f_1fe4;
const EVERY_FRAME_TARGET: usize = 0x00c4_ce10;
const DEFAULT_LOOK: usize = 0x05b5_6080;
const LOAD_LOOK: usize = 0x05ba_fa20;
const OUTFIT_RECORD_OF: usize = 0x0277_8940;
const DRESS: usize = 0x019e_4e60;
/// Where a model record keeps the hash its outfits are filed under.
const RECORD_WARDROBE: usize = 0x21c;
/// A character has at most this many looks, as far as is looked.
const MOST_LOOKS: usize = 128;

/// Read-only registry addresses (verified in `watch.rs`) for reading a lead's live `BASE` slot.
const REG_RECORDS: usize = 0x078a_ba10;
const REG_RECORDS_COUNT: usize = 0x078a_ba18;
const REG_RECORD_SIZE: usize = 0x948;
const REG_BASE_NAME: u32 = 0x3db5_f65a;
const REG_STATES_COUNT: usize = 0x078a_34d4;
const REG_STATES: usize = 0x078a_34d8;
const REG_STATE_SIZE: usize = 0x80;

/// Vicki, and her base skin: one look more than the game gives her (number 15, after her 0 to
/// 14), made of her last look without its clothes and without her lipstick layer. The Vicky
/// mod's Darner builds had it in the place of look 14 by a rule on her outfit file as it was
/// read (alpha 1 to 3.2); a DLL cannot sit there, and the user wants look 14 left as the game
/// has it. So the look is put together by the game's own composer, as its wardrobe makes one.
/// The four: the bottoms `5981b546` and `54451fcd`, the mesh shrug `11a1bdcf`, the heels
/// `b9871841`. NOT `4ddc4266`: the Darner builds' rule switched it off too ("her lipstick
/// layer", for a pale patch on the upper lip), and test 1 of 2026-12-06 left it out: the
/// colour on her nipples and between her legs was gone with it (the user; look 14 with the
/// piece, on the same CNF 1.2.0, has the colour and clean lips). It is the colour layer of
/// those places as well as of the lips, as the first reading of 2026-12-02 had it ("the
/// chest's surface"), and the version the user chose then (test E) kept it.
const VICKI_KEY: u64 = 0x6307_3d1e_e4a0_783a;
const BASE_SKIN_OFF: [u32; 4] = [0x5981_b546, 0x5445_1fcd, 0x11a1_bdcf, 0xb987_1841];

const LUCIA_KEY: u64 = 0x6b13_b6b4_3f95_9856;
const JASON_KEY: u64 = 0xfbf1_dae4_1545_b75d;

/// Lucia's own body parts (bodypart components of her wardrobe that cs_vicki's has not).
#[rustfmt::skip]
const LUCIA_BODY: [u32; 28] = [
    0x0156_dbab, 0x06be_d6f8, 0x07d2_7af3, 0x144e_6ee3, 0x1c2a_333b, 0x1da9_07af, 0x202c_c73f, 0x343c_3d48,
    0x4086_335a, 0x492e_ee75, 0x4940_0ca6, 0x5ba5_864b, 0x5ca5_6403, 0x5f68_91a8, 0x6675_a3a8, 0x998d_7603,
    0x9b09_8d4e, 0xa4ee_28a8, 0xabc6_37da, 0xb669_3d58, 0xc4a5_0ff5, 0xc692_bc3f, 0xcd0b_9b15, 0xdc18_0dce,
    0xdd50_0b66, 0xdde9_3772, 0xf058_5a87, 0xf4bb_0664,
];

static BASE: AtomicUsize = AtomicUsize::new(0);
static WEARS_SAID: AtomicU64 = AtomicU64::new(0);
static WEARS_LAST: Mutex<Option<((u64, [u8; 12], u8, u32), std::time::Instant)>> = Mutex::new(None);
static WEARS_SKIPPED: AtomicU64 = AtomicU64::new(0);
const WEARS_RUN: std::time::Duration = std::time::Duration::from_millis(1000);
/// The game insisting on an outfit of its own (`Lead::insists`): for each lead, the outfits
/// (by filed hash) replaced lately, each with when it was last asked for and how many times in
/// a row.
static INSIST: Mutex<[Vec<(u32, std::time::Instant, u32)>; 2]> = Mutex::new([Vec::new(), Vec::new()]);
/// Asked for again within this long, a replaced outfit counts as asked for in a row.
const INSIST_GAP: std::time::Duration = std::time::Duration::from_millis(5000);
/// This many times in a row and the game is taken to insist. Our own games asked for the same
/// outfit three times in a row at most (logs of 2026-12-06 and 07); the reported one never stopped.
const INSIST_TIMES: u32 = 6;
/// Whether an insisted request is answered "done" without the call (test 2). Off: see
/// `dress_called`.
const INSIST_DONE: bool = false;
/// A look's pieces: {component, wardrobe} pairs.
type Pieces = Vec<(u32, u32)>;

/// Profile of the worn character's model built from its sampled looks.
#[derive(Clone, Default)]
struct CharProfile {
    all_components: Vec<u32>,
    core_pieces: Pieces,
    look_pieces: Pieces,
    has_core: bool,
    look_len: usize,
}

/// Cached composer state and 16-byte look header ring for re-based or stripped game outfits.
struct RebasedCache {
    state: u32,
    prev_state: u32,
    stale: bool,
    look_bufs: [usize; 2],
    active_buf: usize,
    cached_key: Option<(u32, u32, u64, usize, u8)>,
    output_header: Option<u64>,
}

impl RebasedCache {
    const fn new() -> Self {
        Self {
            state: 0,
            prev_state: 0,
            stale: false,
            look_bufs: [0; 2],
            active_buf: 0,
            cached_key: None,
            output_header: None,
        }
    }

    fn hit(&self, cache_key: (u32, u32, u64, usize, u8)) -> Option<u64> {
        let buf = self.look_bufs[self.active_buf];
        (!self.stale && self.cached_key == Some(cache_key) && self.output_header.is_some() && buf != 0).then_some(buf as u64)
    }

    /// Plans state release and next buffer slot without holding the cache lock across game calls.
    fn plan_replace(&self) -> ([Option<u32>; 2], u32, usize) {
        let (to_release, next_prev_state) = if self.stale {
            (
                [(self.prev_state != 0).then_some(self.prev_state), (self.state != 0).then_some(self.state)],
                0,
            )
        } else {
            ([(self.prev_state != 0).then_some(self.prev_state), None], self.state)
        };
        let next_buf = if self.look_bufs[self.active_buf] == 0 {
            self.active_buf
        } else {
            1 - self.active_buf
        };
        (to_release, next_prev_state, next_buf)
    }

    fn invalidate(&mut self) {
        self.cached_key = None;
        self.output_header = None;
    }
}

/// How a composed (`kind == 3`) game outfit should be handled for a swapped character.
#[derive(Debug, PartialEq, Eq)]
enum OutfitAction {
    Allow,
    StripForeignBody(Pieces),
    RebaseOntoCharacter(Pieces),
    ReplaceWithWorn(&'static str),
}
/// The pieces of the looks read this session, by look id and filed hash. Emptied when a
/// session starts.
static PIECES_SEEN: Mutex<Vec<((u32, u32), Option<Pieces>)>> = Mutex::new(Vec::new());
/// The game's outfits the guard has replaced this session (id, filed), each said once.
static GUARDED: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
/// Set while our own code runs on the game's thread in the every-frame hook.
static IN_TICK: AtomicBool = AtomicBool::new(false);
static TICKS: AtomicU64 = AtomicU64::new(0);

/// How it stands with the character a lead is to wear, for the menu.
pub const NOT_YET: usize = 0;
pub const READY: usize = 1;
pub const NO_LOOKS: usize = 2;
pub const NOT_FOUND: usize = 3;

/// One of the two leads, and what is known of the character they wear.
pub struct Lead {
    index: usize,
    name: &'static str,
    key: u64,
    /// The lead's own model: its record and number, and its own default look (16 bytes of
    /// ours); 0 until the game's model map has it.
    record: AtomicUsize,
    number: AtomicUsize,
    own_look: AtomicUsize,
    /// The 16 bytes of ours that hold the other character's look, handed to the game.
    look: AtomicUsize,
    /// The character those bytes are of (its model key; 0: none taken yet), the hash its looks
    /// are filed under, how many looks it has, and how it stands ([`READY`], ...).
    other: AtomicU64,
    /// That character's own model (number and record), for "swap places": peds of it are
    /// dressed as the lead. `NO_MODEL` and 0 while no character is taken.
    other_number: AtomicUsize,
    other_record: AtomicUsize,
    /// Cleared when a session starts: the lead's own look's files are then asked for again
    /// for the character's model.
    stand_in_asked: AtomicBool,
    /// Cleared when a session starts: "body: theirs" then asks for the look's files again.
    body_asked: AtomicBool,
    filed: AtomicUsize,
    looks: AtomicUsize,
    status: AtomicUsize,
    busy: AtomicBool,
    /// Cleared when a session starts: the look's files are then asked for again.
    loaded: AtomicBool,
    /// The pieces of the look the lead wears now (the other character's body and clothes), for
    /// the guard against outfits with no body. Empty: not known.
    wearing_pieces: Mutex<Pieces>,
    /// Component profile across the worn character's looks (used so shared `LUCIA_BODY`
    /// components and full wardrobe changes are never rejected as Lucia's own body).
    char_profile: Mutex<CharProfile>,
    /// Core component hashes of the character previously worn by this lead in the same session,
    /// so switching directly between two swapped characters without save/load can still re-base.
    prev_core: Mutex<Vec<u32>>,
    /// Union of component hashes of all previously worn/previewed swapped characters this session
    /// (sorted), so watcher caches never contaminate subsequent characters on re-base.
    session_other_components: Mutex<Vec<u32>>,
    /// Majority body component hashes of the lead's own model across their looks.
    own_core: Mutex<Vec<u32>>,
    /// Cached composer output for re-based / stripped composed outfits.
    rebased: Mutex<RebasedCache>,
    /// The base skin (see [`BASE_SKIN_OFF`]): the composer's state the look lives in (0: none
    /// yet), the 16 bytes of ours that hold the character's last look (its files are the base
    /// skin's), whether the base skin is what the lead wears now, whether it has been made in
    /// this session, whether the state is of a session before, and whether the player is still
    /// to be dressed in it.
    skin_state: AtomicUsize,
    skin_files: AtomicUsize,
    skin_worn: AtomicBool,
    skin_made: AtomicBool,
    skin_stale: AtomicBool,
    skin_retry: AtomicUsize,
    /// Strip (see `settings::strip_pieces`): the composer's state the stripped look is put
    /// together in, whether that state is of a session before, the 16 bytes of the character's
    /// own look its files are asked for, and whether the lead wears the stripped look now.
    strip_state: AtomicUsize,
    strip_stale: AtomicBool,
    strip_files: AtomicUsize,
    strip_worn: AtomicBool,
    /// What the every-frame hook last acted on: (key, look, off, wardrobe_off, strip).
    seen: Mutex<Option<(u64, usize, bool, bool, u8)>>,
}

impl Lead {
    const fn new(index: usize, name: &'static str, key: u64) -> Lead {
        Lead {
            index,
            name,
            key,
            record: AtomicUsize::new(0),
            number: AtomicUsize::new(NO_MODEL as usize),
            own_look: AtomicUsize::new(0),
            look: AtomicUsize::new(0),
            other: AtomicU64::new(0),
            other_number: AtomicUsize::new(NO_MODEL as usize),
            other_record: AtomicUsize::new(0),
            stand_in_asked: AtomicBool::new(false),
            body_asked: AtomicBool::new(false),
            filed: AtomicUsize::new(0),
            looks: AtomicUsize::new(0),
            status: AtomicUsize::new(NOT_YET),
            busy: AtomicBool::new(false),
            loaded: AtomicBool::new(true),
            wearing_pieces: Mutex::new(Vec::new()),
            char_profile: Mutex::new(CharProfile {
                all_components: Vec::new(),
                core_pieces: Vec::new(),
                look_pieces: Vec::new(),
                has_core: false,
                look_len: 0,
            }),
            prev_core: Mutex::new(Vec::new()),
            session_other_components: Mutex::new(Vec::new()),
            own_core: Mutex::new(Vec::new()),
            rebased: Mutex::new(RebasedCache::new()),
            skin_state: AtomicUsize::new(0),
            skin_files: AtomicUsize::new(0),
            skin_worn: AtomicBool::new(false),
            skin_made: AtomicBool::new(false),
            skin_stale: AtomicBool::new(false),
            skin_retry: AtomicUsize::new(0),
            strip_state: AtomicUsize::new(0),
            strip_stale: AtomicBool::new(false),
            strip_files: AtomicUsize::new(0),
            strip_worn: AtomicBool::new(false),
            seen: Mutex::new(None),
        }
    }
}

static LEADS: [Lead; settings::LEADS] = [Lead::new(0, "Lucia", LUCIA_KEY), Lead::new(1, "Jason", JASON_KEY)];

/// For the menu: how many looks the character a lead wears has (0: not known yet).
pub fn looks(lead: usize) -> usize {
    let l = &LEADS[lead];
    if l.other.load(Relaxed) == settings::character(lead).key { l.looks.load(Relaxed) } else { 0 }
}

/// How many looks the mod adds to those of the character a lead is to wear: Vicki's base skin.
pub fn extra_looks(lead: usize) -> usize {
    usize::from(settings::character(lead).key == VICKI_KEY)
}

/// For the menu: how it stands with the character a lead is to wear.
pub fn status(lead: usize) -> usize {
    let l = &LEADS[lead];
    if l.other.load(Relaxed) == settings::character(lead).key { l.status.load(Relaxed) } else { NOT_YET }
}

fn at(rva: usize) -> usize {
    BASE.load(Relaxed) + rva
}

#[derive(Clone, Copy)]
struct Model {
    number: u32,
    record: usize,
}

fn record_of(number: u32) -> Option<usize> {
    if number == NO_MODEL {
        return None;
    }
    let in_use = mem::u64(at(IN_USE))? as usize;
    if mem::u8(in_use + (number >> 3) as usize)? >> (number & 7) & 1 == 0 {
        return None;
    }
    let records = mem::u64(at(RECORDS))? as usize;
    let stride = mem::u32(at(STRIDE))? as usize;
    if records == 0 {
        return None;
    }
    let record = mem::u64(records + number as usize * stride)? as usize;
    (record != 0).then_some(record)
}

/// The model of `key`, the way the game's own lookup goes through its map.
fn lookup(key: u64) -> Option<Model> {
    let buckets = u64::from(mem::u32(at(MAP_COUNT))?);
    if key == 0 || buckets == 0 {
        return None;
    }
    let bucket = at(MAP_BUCKETS) + (key % buckets) as usize * BUCKET;
    let entries = (mem::u32(bucket + 4)? as usize).min(1 << 20);
    let (keys, numbers) = (mem::u64(bucket + 8)? as usize, mem::u64(bucket + 0x18)? as usize);
    let i = (0..entries).find(|&i| mem::u64(keys + i * 8) == Some(key))?;
    let number = mem::u32(numbers + i * 4)? & NO_MODEL;
    Some(Model { number, record: record_of(number)? })
}

fn local_player() -> u64 {
    mem::u64(at(LOCAL_PLAYER)).unwrap_or(0)
}

type DefaultLook = unsafe extern "C" fn(*mut u8, u32, u32);
type LoadLook = unsafe extern "C" fn(*mut u8, u32, *const u8, u8);
type OutfitRecordOf = unsafe extern "C" fn(*const u8) -> u64;
type Dress = unsafe extern "C" fn(u64, *const u8, u8, u64, *const u8, *const u8) -> u8;

/// The game's routines this calls, on its own threads, with the arguments its own code gives them.
fn default_look() -> DefaultLook {
    unsafe { std::mem::transmute(at(DEFAULT_LOOK)) }
}
fn load_look() -> LoadLook {
    unsafe { std::mem::transmute(at(LOAD_LOOK)) }
}

/// A model's look of that number, as the game's routine fills it (12 bytes of the 16), and the
/// hash it is filed under.
fn look_of(number: u32, index: usize) -> ([u8; 16], u32) {
    let mut look = [0u8; 16];
    // SAFETY: the game's routine that fills a model's default appearance, 16 bytes of ours.
    unsafe { default_look()(look.as_mut_ptr(), number, index as u32) };
    (look, u32::from_le_bytes([look[4], look[5], look[6], look[7]]))
}

/// Has the game load a look's files for a model, as its make-the-player routine does.
fn ask_files(number: u32, look: usize) {
    let out: &'static mut [u8; 0x40] = Box::leak(Box::new([0u8; 0x40]));
    // SAFETY: the game's loader with the arguments its make-the-player routine gives it.
    unsafe { load_look()(out.as_mut_ptr(), number, look as *const u8, 1) };
}

impl Lead {
    /// The lead's own model, once the game's model map has it: its record, its number, and
    /// its own default look.
    fn known(&self) -> bool {
        if self.record.load(Relaxed) != 0 {
            return true;
        }
        let Some(own) = lookup(self.key) else {
            return false;
        };
        if self.busy.swap(true, Relaxed) {
            return false;
        }
        if self.record.load(Relaxed) == 0 {
            let look: &'static mut [u8; 16] = Box::leak(Box::new(look_of(own.number, 0).0));
            self.own_look.store(look.as_ptr() as usize, Relaxed);
            self.number.store(own.number as usize, Relaxed);
            self.record.store(own.record, Relaxed);
        }
        self.busy.store(false, Relaxed);
        true
    }

    /// Whether the lead is to wear another character now, and that character's look is taken.
    fn wearing(&self) -> bool {
        let key = settings::character(self.index).key;
        if key == 0 || settings::restore() || !self.known() {
            return false;
        }
        if self.other.load(Relaxed) == key {
            return self.status.load(Relaxed) == READY;
        }
        if self.busy.swap(true, Relaxed) {
            return false;
        }
        let taken = self.take(key);
        self.busy.store(false, Relaxed);
        taken
    }

    /// Read-only check: whether this lead currently has a loaded character ready to wear
    /// (never invokes `take()` / `load_look` from inside dress, build, or state hooks).
    fn wearing_ready(&self) -> bool {
        !settings::restore()
            && settings::character(self.index).key != 0
            && self.record.load(Relaxed) != 0
            && self.other.load(Relaxed) != 0
            && self.status.load(Relaxed) == READY
    }

    /// Takes the character of `key`: counts its looks, takes the one asked for into our 16
    /// bytes, and has the game load that look's files for the lead's model.
    fn take(&self, key: u64) -> bool {
        let who = settings::character(self.index).name;
        let prev_key = self.other.load(Relaxed);
        let prev_ready = self.status.load(Relaxed) == READY;
        self.other_number.store(NO_MODEL as usize, Relaxed);
        self.other_record.store(0, Relaxed);
        let Some(other) = lookup(key) else {
            self.looks.store(0, Relaxed);
            self.status.store(NOT_FOUND, Relaxed);
            self.other.store(key, Relaxed);
            say(format_args!("{} wears: {who} (key {key:#018x}) is not among the game's models: left as the game has them", self.name));
            return false;
        };
        if prev_key != 0 && prev_key != key && prev_ready {
            let (prev_all, prev_core_list): (Vec<u32>, Vec<u32>) = self
                .char_profile
                .lock()
                .map(|p| (p.all_components.clone(), p.core_pieces.iter().map(|&(c, _)| c).collect()))
                .unwrap_or_default();
            if !prev_all.is_empty() {
                if let Ok(mut seen_other) = self.session_other_components.lock() {
                    seen_other.extend(prev_all);
                    seen_other.sort_unstable();
                    seen_other.dedup();
                    if seen_other.len() > 4096 {
                        seen_other.truncate(4096);
                    }
                }
            }
            if let Ok(mut said) = GUARDED.lock() {
                said.clear();
            }
            if !prev_core_list.is_empty() {
                if let Ok(mut pc) = self.prev_core.lock() {
                    *pc = prev_core_list;
                }
            }
        }
        let filed = mem::u32(other.record + RECORD_WARDROBE).unwrap_or(0);
        let count = count_looks(other.number, filed);
        if count == 0 {
            self.looks.store(0, Relaxed);
            self.status.store(NO_LOOKS, Relaxed);
            self.other.store(key, Relaxed);
            say(format_args!(
                "{} wears: {who} (model {}) has no looks of its own (filed under {filed:#010x}): cannot be worn, left as the game has them",
                self.name, other.number
            ));
            return false;
        }
        // The look asked for: one of the character's own, or the one the mod adds after them
        // (Vicki's base skin); if that cannot be made, her last look.
        let asked = settings::look(self.index).min(count - 1 + extra_looks(self.index));
        let skin = if asked == count { self.base_skin(other.number, count, filed) } else { None };
        let index = if skin.is_some() { count } else { asked.min(count - 1) };
        let (new, stripped) = match skin {
            Some(made) => (made, false),
            None => {
                let base = look_of(other.number, index).0;
                match self.strip_look(base) {
                    Some(made) => {
                        // The look whose files are asked for is the character's own (before the strip).
                        let files = match self.strip_files.load(Relaxed) {
                            0 => {
                                let fresh: &'static mut [u8; 16] = Box::leak(Box::new([0u8; 16]));
                                self.strip_files.store(fresh.as_ptr() as usize, Relaxed);
                                fresh.as_ptr() as usize
                            }
                            there => there,
                        };
                        // SAFETY: 16 bytes of ours, written on the game's own thread.
                        unsafe { std::ptr::copy_nonoverlapping(base.as_ptr(), files as *mut u8, 12) };
                        (made, true)
                    }
                    None => (base, false),
                }
            }
        };
        let look = match self.look.load(Relaxed) {
            0 => {
                let fresh: &'static mut [u8; 16] = Box::leak(Box::new([0u8; 16]));
                self.look.store(fresh.as_ptr() as usize, Relaxed);
                fresh.as_ptr() as usize
            }
            there => there,
        };
        // SAFETY: the 16 bytes of ours for this lead's look, written on the game's own thread.
        unsafe { std::ptr::copy_nonoverlapping(new.as_ptr(), look as *mut u8, 12) };
        self.skin_worn.store(skin.is_some(), Relaxed);
        self.strip_worn.store(stripped, Relaxed);
        if skin.is_none() {
            if stripped {
                ask_files(self.number.load(Relaxed) as u32, self.strip_files.load(Relaxed));
            } else {
                ask_files(self.number.load(Relaxed) as u32, look);
                self.note_pieces(look, who);
            }
        }
        // Build the lead's own core body component set once (without holding any mutex during game calls).
        let need_own = self.own_core.lock().is_ok_and(|o| o.is_empty());
        if need_own {
            let own_num = self.number.load(Relaxed) as u32;
            let own_filed = mem::u32(self.record.load(Relaxed) + RECORD_WARDROBE).unwrap_or(0);
            let own_count = count_looks(own_num, own_filed);
            let mut own_samples = sample_model_looks(own_num, own_filed, own_count);
            if own_samples.is_empty() {
                let own_look = self.own_look.load(Relaxed) as u64;
                if own_look != 0 {
                    if let Some(p) = look_pieces_quiet(own_look).filter(|p| !p.is_empty()) {
                        own_samples.push(p);
                    }
                }
            }
            if !own_samples.is_empty() {
                let own = build_own_core(self.index, &own_samples);
                if let Ok(mut held) = self.own_core.lock() {
                    *held = own;
                }
            }
        }
        // Build the character's component profile across up to 8 sampled looks.
        let current_pieces = self.wearing_pieces.lock().map(|p| p.clone()).unwrap_or_default();
        let sampled = sample_model_looks(other.number, filed, count);
        let profile = build_char_profile(&sampled, &current_pieces);
        let shared_lucia = if self.index == 0 {
            LUCIA_BODY.iter().filter(|c| profile.all_components.contains(c)).count()
        } else {
            0
        };
        let (all_len, core_len, has_core) = (profile.all_components.len(), profile.core_pieces.len(), profile.has_core);
        if let Ok(mut held) = self.char_profile.lock() {
            *held = profile;
        }
        if let Ok(mut rb) = self.rebased.lock() {
            rb.invalidate();
        }
        // The hash the character's looks are filed under: put_on and the worn check compare
        // against it (dropped by the PR #36 patch; without it put_on said "has no look 0").
        self.filed.store(filed as usize, Relaxed);
        self.looks.store(count, Relaxed);
        // `loaded` is left as it is: the files are asked for again when the lead's ped is
        // built this session, as the built-in mod and alpha 4.0 did.
        self.other_number.store(other.number as usize, Relaxed);
        self.other_record.store(other.record, Relaxed);
        self.stand_in_asked.store(false, Relaxed);
        self.status.store(READY, Relaxed);
        self.other.store(key, Relaxed);
        say(format_args!(
            "{} wears: peds of {}'s model {} (record {:#x}) are dressed as {who} in {:02x?} (model {}, look {index} of {count}; profile: {all_len} components, core {core_len} ({}), {shared_lucia} shared with LUCIA_BODY excluded); its files were asked for",
            self.name,
            self.name,
            self.number.load(Relaxed),
            self.record.load(Relaxed),
            &new[..12],
            other.number,
            if has_core { "sampled" } else { "single-look" }
        ));
        true
    }

    /// Asks the game to dress the player (if a ped of this lead's model) in `look` at once.
    fn dress_player(&self, look: usize, what: &str) -> bool {
        let player = local_player();
        let model = mem::u64(player as usize + 0x20);
        let theirs = self.body_theirs() && model == Some(self.other_record.load(Relaxed) as u64);
        if player == 0 || (model != Some(self.record.load(Relaxed) as u64) && !theirs) {
            say(format_args!("  the player is not {} now: it shows when the game next dresses them", self.name));
            return true;
        }
        // SAFETY: two of the game's routines with the arguments its own code gives them.
        let (record_of, dress): (OutfitRecordOf, Dress) = unsafe { (std::mem::transmute(at(OUTFIT_RECORD_OF)), std::mem::transmute(at(DRESS))) };
        // SAFETY: as above, on the game's own thread.
        let record = unsafe { record_of(look as *const u8) } as usize;
        let Some(token) = mem::u64(record + 0x3d8).filter(|_| record >= 0x1_0000) else {
            say(format_args!("  the outfit record of {what} was not found: it shows when the game next dresses them"));
            return false;
        };
        let blocks = [[0u8; 32]; 2];
        // SAFETY: as above; the blocks are ours and empty.
        let done = unsafe { dress(player, look as *const u8, 2, token, blocks[0].as_ptr(), blocks[1].as_ptr()) };
        say(format_args!("  the game was asked to dress the player's ped at {player:#x} in {what}: {}", if done != 0 { "taken" } else { "refused" }));
        done != 0
    }

    /// After a change of the character or of the look, or the mod turned on: the look asked
    /// for is taken into the same 16 bytes, its files asked for, and the player dressed in it.
    fn put_on(&self) {
        if !self.wearing() {
            return;
        }
        let Some(other) = lookup(self.other.load(Relaxed)) else {
            return;
        };
        let count = self.looks.load(Relaxed).max(1);
        let asked = settings::look(self.index).min(count - 1 + extra_looks(self.index));
        let skin = if asked == count { self.base_skin(other.number, count, self.filed.load(Relaxed) as u32) } else { None };
        let index = if skin.is_some() { count } else { asked.min(count - 1) };
        let (new, stripped) = match skin {
            Some(made) => (made, false),
            None => {
                let (base, under) = look_of(other.number, index);
                if under as usize != self.filed.load(Relaxed) {
                    say(format_args!("{} wears: {} has no look {index}: the look stays as it is", self.name, settings::character(self.index).name));
                    return;
                }
                match self.strip_look(base) {
                    Some(made) => {
                        let files = match self.strip_files.load(Relaxed) {
                            0 => {
                                let fresh: &'static mut [u8; 16] = Box::leak(Box::new([0u8; 16]));
                                self.strip_files.store(fresh.as_ptr() as usize, Relaxed);
                                fresh.as_ptr() as usize
                            }
                            there => there,
                        };
                        // SAFETY: 16 bytes of ours, written on the game's own thread.
                        unsafe { std::ptr::copy_nonoverlapping(base.as_ptr(), files as *mut u8, 12) };
                        (made, true)
                    }
                    None => (base, false),
                }
            }
        };
        let look = self.look.load(Relaxed);
        if look == 0 {
            return;
        }
        // SAFETY: the 16 bytes of ours for this lead's look, written on the game's own thread.
        unsafe { std::ptr::copy_nonoverlapping(new.as_ptr(), look as *mut u8, 12) };
        self.skin_worn.store(skin.is_some(), Relaxed);
        self.strip_worn.store(stripped, Relaxed);
        if skin.is_none() {
            if stripped {
                ask_files(self.number.load(Relaxed) as u32, self.strip_files.load(Relaxed));
            } else {
                ask_files(self.number.load(Relaxed) as u32, look);
                self.note_pieces(look, settings::character(self.index).name);
            }
        }
        let current_pieces = self.wearing_pieces.lock().map(|p| p.clone()).unwrap_or_default();
        if !current_pieces.is_empty() {
            if let Ok(mut prof) = self.char_profile.lock() {
                prof.look_len = current_pieces.len();
                for &(c, _) in &current_pieces {
                    if let Err(pos) = prof.all_components.binary_search(&c) {
                        prof.all_components.insert(pos, c);
                    }
                }
                prof.look_pieces = current_pieces.clone();
                if prof.has_core {
                    for (cc, cv) in &mut prof.core_pieces {
                        if let Some(&(_, v)) = current_pieces.iter().find(|&&(c, _)| c == *cc) {
                            *cv = v;
                        }
                    }
                } else {
                    prof.core_pieces = current_pieces;
                }
            }
        }
        if let Ok(mut rb) = self.rebased.lock() {
            rb.invalidate();
        }
        say(format_args!(
            "{} wears: the look is now {:02x?} ({}, look {index}{})",
            self.name,
            &new[..12],
            settings::character(self.index).name,
            if skin.is_some() { ", the base skin" } else { "" }
        ));
        // A look just made is at times not taken in the same frame: asked again for a while.
        let dressed = self.dress_player(look, if skin.is_some() { "the base skin" } else { "the other look" });
        self.skin_retry.store(if skin.is_some() && !dressed { 60 } else { 0 }, Relaxed);
    }

    /// The look whose files the worn look needs: itself, or for the base skin the character's
    /// last look (the base skin is that look with pieces left out).
    fn files_look(&self) -> usize {
        if self.strip_worn.load(Relaxed) && self.strip_files.load(Relaxed) != 0 {
            self.strip_files.load(Relaxed)
        } else if self.skin_worn.load(Relaxed) {
            self.skin_files.load(Relaxed)
        } else {
            self.look.load(Relaxed)
        }
    }

    /// Vicki's base skin (see [`BASE_SKIN_OFF`]): her last look's pieces without the five, put
    /// together by the game's composer in a state of ours, which the look lives in until it is
    /// made again. `None`: it could not be made now.
    fn base_skin(&self, number: u32, count: usize, filed: u32) -> Option<[u8; 16]> {
        let who = settings::character(self.index).name;
        let (last, _) = look_of(number, count - 1);
        let files = match self.skin_files.load(Relaxed) {
            0 => {
                let fresh: &'static mut [u8; 16] = Box::leak(Box::new([0u8; 16]));
                self.skin_files.store(fresh.as_ptr() as usize, Relaxed);
                fresh.as_ptr() as usize
            }
            there => there,
        };
        // SAFETY: 16 bytes of ours, written on the game's own thread.
        unsafe { std::ptr::copy_nonoverlapping(last.as_ptr(), files as *mut u8, 12) };
        ask_files(self.number.load(Relaxed) as u32, files);
        let Some(whole) = look_pieces(files as u64).filter(|p| !p.is_empty()) else {
            say(format_args!("{} wears: {who}'s base skin: the pieces of look {} could not be read: not made", self.name, count - 1));
            return None;
        };
        let strip = settings::strip_pieces(self.index);
        let pieces: Pieces = whole
            .iter()
            .filter(|p| !BASE_SKIN_OFF.contains(&p.0) && !strip.contains(&p.0))
            .copied()
            .collect();
        let c = composer();
        let mut out = Sixteen([0; 16]);
        let (place, blocks) = (Sixteen([0; 16]), [[0u8; 32]; 2]);
        let stale = self.skin_stale.swap(false, Relaxed);
        let mut made = false;
        // SAFETY: on the game's own thread, under the game's lock for its composer, with a state
        // that is ours; the routines get the arguments the game's own composer gives them (as
        // the test builds 0.5.3 to 0.5.6 did).
        unsafe {
            (c.lock)(c.the_lock);
            let mut state = self.skin_state.load(Relaxed) as u32;
            if state != 0 && stale {
                // The state of the session before is given back first.
                (c.clear)(state);
                (c.release)(state);
                state = 0;
            }
            if state == 0 {
                let (mut fresh, mut reused) = (0u32, 0u8);
                (c.alloc)(&mut fresh, &mut reused, 1);
                if fresh != 0 && fresh != u32::MAX {
                    state = fresh;
                }
                self.skin_state.store(state as usize, Relaxed);
            }
            if state != 0 {
                (c.clear)(state);
                for piece in &pieces {
                    let pair = [piece.0, piece.1];
                    (c.add)(pair.as_ptr(), state, 0, 0);
                }
                let entry = (c.entry_of)(state) as usize;
                if entry >= 0x1_0000 && mem::u32(entry + 4).is_some() {
                    if mem::u32(entry + 4) == Some(0) {
                        ((entry + 4) as *mut u32).write_unaligned(filed ^ 0x5a5a_0015);
                    }
                    (c.recompute)(entry as u64);
                    (c.make)(out.0.as_mut_ptr(), entry as u64, 1, place.0.as_ptr(), blocks[0].as_ptr(), blocks[1].as_ptr());
                    made = out.0[..8] != [0u8; 8];
                }
            }
            (c.unlock)(c.the_lock);
        }
        say(format_args!(
            "{} wears: {who}'s base skin: look {} has {} pieces, {} left out, {} put together: {}",
            self.name,
            count - 1,
            whole.len(),
            whole.len() - pieces.len(),
            pieces.len(),
            if made { format!("the look made is {:02x?}", &out.0[..12]) } else { "no look came of it".to_string() }
        ));
        if !made {
            return None;
        }
        if let Ok(mut held) = self.wearing_pieces.lock() {
            *held = pieces;
        }
        self.skin_made.store(true, Relaxed);
        Some(out.0)
    }

    /// The look at `base` with the strip groups' components left out, put together by the game's
    /// composer in a state of ours (the way `base_skin` does it). `None`: no strip group removes
    /// anything from this look, or it could not be made now.
    fn strip_look(&self, base: [u8; 16]) -> Option<[u8; 16]> {
        let strip = settings::strip_pieces(self.index);
        if strip.is_empty() {
            return None;
        }
        let whole = look_pieces(base.as_ptr() as u64).filter(|p| !p.is_empty())?;
        if !whole.iter().any(|(c, _)| strip.contains(c)) {
            return None;
        }
        let pieces: Pieces = whole.iter().copied().filter(|(c, _)| !strip.contains(c)).collect();
        if pieces.is_empty() {
            return None;
        }
        let filed = mem::u32(base.as_ptr() as usize + 4).unwrap_or(0);
        let c = composer();
        let mut out = Sixteen([0; 16]);
        let (place, blocks) = (Sixteen([0; 16]), [[0u8; 32]; 2]);
        let stale = self.strip_stale.swap(false, Relaxed);
        let mut made = false;
        // SAFETY: on the game's own thread, under the game's lock for its composer, with a state
        // that is ours; the routines get the arguments the game's own composer gives them.
        unsafe {
            (c.lock)(c.the_lock);
            let mut state = self.strip_state.load(Relaxed) as u32;
            if state != 0 && stale {
                (c.clear)(state);
                (c.release)(state);
                state = 0;
            }
            if state == 0 {
                let (mut fresh, mut reused) = (0u32, 0u8);
                (c.alloc)(&mut fresh, &mut reused, 1);
                if fresh != 0 && fresh != u32::MAX {
                    state = fresh;
                }
                self.strip_state.store(state as usize, Relaxed);
            }
            if state != 0 {
                (c.clear)(state);
                for piece in &pieces {
                    let pair = [piece.0, piece.1];
                    (c.add)(pair.as_ptr(), state, 0, 0);
                }
                let entry = (c.entry_of)(state) as usize;
                if entry >= 0x1_0000 && mem::u32(entry + 4).is_some() {
                    if mem::u32(entry + 4) == Some(0) {
                        ((entry + 4) as *mut u32).write_unaligned(filed ^ 0x5a5a_0015);
                    }
                    (c.recompute)(entry as u64);
                    (c.make)(out.0.as_mut_ptr(), entry as u64, 1, place.0.as_ptr(), blocks[0].as_ptr(), blocks[1].as_ptr());
                    made = out.0[..8] != [0u8; 8];
                }
            }
            (c.unlock)(c.the_lock);
        }
        say(format_args!(
            "{} wears: strip: look has {} pieces, {} left out, {} put together: {}",
            self.name,
            whole.len(),
            whole.len() - pieces.len(),
            pieces.len(),
            if made { format!("the look made is {:02x?}", &out.0[..12]) } else { "no look came of it".to_string() }
        ));
        if !made {
            return None;
        }
        if let Ok(mut held) = self.wearing_pieces.lock() {
            *held = pieces;
        }
        Some(out.0)
    }

    /// In a new session the base skin's look is gone with the session before: made again at
    /// the first request to dress or build a ped, into the same 16 bytes.
    fn skin_again(&self) {
        if !self.skin_worn.load(Relaxed) || self.skin_made.load(Relaxed) {
            return;
        }
        let key = settings::character(self.index).key;
        if key == 0 || settings::restore() || self.other.load(Relaxed) != key || self.status.load(Relaxed) != READY {
            return;
        }
        let (Some(other), look) = (lookup(key), self.look.load(Relaxed)) else {
            return;
        };
        // Tried once a session: if it cannot be made, the look of the session before stays in
        // the 16 bytes and the guard decides.
        self.skin_made.store(true, Relaxed);
        if let Some(made) = self.base_skin(other.number, self.looks.load(Relaxed).max(1), self.filed.load(Relaxed) as u32) {
            // SAFETY: the 16 bytes of ours for this lead's look, written on the game's own thread.
            unsafe { std::ptr::copy_nonoverlapping(made.as_ptr(), look as *mut u8, 12) };
        }
    }

    /// The lead as the game has them again, at once: dressed in their own default look.
    fn take_off(&self) {
        if let Ok(mut rb) = self.rebased.lock() {
            rb.invalidate();
        }
        let own = self.own_look.load(Relaxed);
        if !self.known() || own == 0 {
            return;
        }
        ask_files(self.number.load(Relaxed) as u32, own);
        self.dress_player(own, "their own default look");
    }

    /// Has the game load the look's files for the lead's model if this session has not yet.
    fn files_this_session(&self, look: u64) {
        if self.loaded.swap(true, Relaxed) || look == 0 {
            return;
        }
        let files = if self.wearing_ready() { self.files_look() } else { look as usize };
        ask_files(self.number.load(Relaxed) as u32, files);
        say(format_args!("{} wears: a new session: the look's files were asked for again", self.name));
    }

    /// The look to put on in place of `appearance`, if any (may compose a re-based outfit).
    fn worn(&self, appearance: u64) -> Option<u64> {
        self.worn_under(appearance, settings::wardrobe(self.index), true)
    }

    /// Read-only check of whether `appearance` would be replaced (never invokes `composer()`).
    fn worn_peek(&self, appearance: u64) -> Option<u64> {
        self.worn_under(appearance, settings::wardrobe(self.index), false)
    }

    /// Whether `appearance` matches our own composed re-based look header.
    fn is_rebased_look(&self, appearance: u64) -> bool {
        let Some(hdr) = mem::u64(appearance as usize) else {
            return false;
        };
        self.rebased.lock().is_ok_and(|rb| rb.output_header == Some(hdr))
    }

    /// Retries reading `wearing_pieces`, `char_profile`, or `own_core` if an earlier read failed.
    fn ensure_profiles(&self) {
        let need_char = self.char_profile.lock().is_ok_and(|p| p.look_len == 0)
            || self.wearing_pieces.lock().is_ok_and(|w| w.is_empty());
        let need_own = self.own_core.lock().is_ok_and(|o| o.is_empty());
        if !need_char && !need_own {
            return;
        }
        if need_own {
            let own_num = self.number.load(Relaxed) as u32;
            let own_filed = mem::u32(self.record.load(Relaxed) + RECORD_WARDROBE).unwrap_or(0);
            let own_count = count_looks(own_num, own_filed);
            let mut own_samples = sample_model_looks(own_num, own_filed, own_count);
            if own_samples.is_empty() {
                let own_look = self.own_look.load(Relaxed) as u64;
                if own_look != 0 {
                    if let Some(p) = look_pieces_quiet(own_look).filter(|p| !p.is_empty()) {
                        own_samples.push(p);
                    }
                }
            }
            if !own_samples.is_empty() {
                let own = build_own_core(self.index, &own_samples);
                if let Ok(mut held) = self.own_core.lock() {
                    *held = own;
                }
            }
        }
        if need_char {
            let look = self.look.load(Relaxed);
            if look != 0 {
                if let Some(pieces) = look_pieces_quiet(look as u64).filter(|p| !p.is_empty()) {
                    if let Ok(mut w) = self.wearing_pieces.lock() {
                        if w.is_empty() {
                            *w = pieces.clone();
                        }
                    }
                    let other_num = self.other_number.load(Relaxed) as u32;
                    let filed = self.filed.load(Relaxed) as u32;
                    let count = self.looks.load(Relaxed);
                    let sampled = if other_num != NO_MODEL && count > 0 {
                        sample_model_looks(other_num, filed, count)
                    } else {
                        Vec::new()
                    };
                    let profile = build_char_profile(&sampled, &pieces);
                    if let Ok(mut held) = self.char_profile.lock() {
                        *held = profile;
                    }
                }
            }
        }
    }

    /// Composes `pieces` into a cached `kind == 3` look via `composer()` using a fresh composer
    /// state on every cache miss (keeping only the previously worn state alive until the next swap).
    /// Returns `(look_buf, state_handle, in_state_count)` on success.
    /// Never holds a Rust Mutex across game composer calls.
    fn compose_rebased(&self, input_id: u32, input_filed: u32, pieces: &[(u32, u32)]) -> Option<(u64, u32, u32)> {
        if pieces.is_empty() {
            return None;
        }
        let cache_key = (input_id, input_filed, self.other.load(Relaxed), settings::look(self.index), settings::strip_mask(self.index));
        let (to_release, next_prev_state, next_buf, mut look_buf) = {
            let rb = self.rebased.lock().ok()?;
            if let Some(buf) = rb.hit(cache_key) {
                return Some((buf, rb.state, pieces.len() as u32));
            }
            let (to_release, next_prev_state, next_buf) = rb.plan_replace();
            (to_release, next_prev_state, next_buf, rb.look_bufs[next_buf])
        };
        let filed = self.filed.load(Relaxed) as u32;
        let c = composer();
        let mut out = Sixteen([0; 16]);
        let (place, blocks) = (Sixteen([0; 16]), [[0u8; 32]; 2]);
        let mut made = false;
        let mut fresh = 0u32;
        let mut in_state = 0u32;
        // SAFETY: on the game's own thread, under the game's composer lock, with a freshly
        // allocated state of ours and no Rust Mutex held across the game calls.
        unsafe {
            (c.lock)(c.the_lock);
            for old in to_release.into_iter().flatten() {
                (c.clear)(old);
                (c.release)(old);
            }
            let mut reused = 0u8;
            (c.alloc)(&mut fresh, &mut reused, 1);
            if fresh != 0 && fresh != u32::MAX {
                (c.clear)(fresh);
                for &(comp, var) in pieces {
                    let pair = [comp, var];
                    (c.add)(pair.as_ptr(), fresh, 0, 0);
                }
                let entry = (c.entry_of)(fresh) as usize;
                in_state = mem::u32(entry + 0x4c).unwrap_or(0);
                if entry >= 0x1_0000 && mem::u32(entry + 4).is_some() && in_state > 0 {
                    // Always write our target filed hash so recycled slots never inherit an older character's.
                    ((entry + 4) as *mut u32).write_unaligned(filed ^ 0x5a5a_0025);
                    (c.recompute)(entry as u64);
                    (c.make)(out.0.as_mut_ptr(), entry as u64, 1, place.0.as_ptr(), blocks[0].as_ptr(), blocks[1].as_ptr());
                    made = out.0[..8] != [0u8; 8];
                }
                if !made {
                    (c.clear)(fresh);
                    (c.release)(fresh);
                    fresh = 0;
                }
            } else {
                fresh = 0;
            }
            (c.unlock)(c.the_lock);
        }
        if !made {
            if let Ok(mut rb) = self.rebased.lock() {
                rb.prev_state = next_prev_state;
                rb.state = 0;
                rb.stale = false;
                rb.invalidate();
            }
            say(format_args!(
                "{} wears: compose_rebased failed for {} (wanted {} pieces, in_state={in_state})",
                self.name,
                settings::character(self.index).name,
                pieces.len()
            ));
            return None;
        }
        if look_buf == 0 {
            let buf: &'static mut [u8; 16] = Box::leak(Box::new([0u8; 16]));
            look_buf = buf.as_ptr() as usize;
        }
        // SAFETY: 16 bytes owned by us, written on the game's thread.
        unsafe { std::ptr::copy_nonoverlapping(out.0.as_ptr(), look_buf as *mut u8, 12) };
        let hdr = u64::from_le_bytes([out.0[0], out.0[1], out.0[2], out.0[3], out.0[4], out.0[5], out.0[6], out.0[7]]);
        if let Ok(mut rb) = self.rebased.lock() {
            rb.prev_state = next_prev_state;
            rb.state = fresh;
            rb.stale = false;
            rb.look_bufs[next_buf] = look_buf;
            rb.active_buf = next_buf;
            rb.cached_key = Some(cache_key);
            rb.output_header = Some(hdr);
        }
        Some((look_buf as u64, fresh, in_state))
    }

    /// How many times in a row the game has now asked for the outfit at `appearance`, which is
    /// about to be replaced because the wardrobe is OFF; 0 for a request that does not count.
    /// From `INSIST_TIMES` on the game is taken to insist (`dress_called` then answers "done").
    ///
    /// Reported 2026-12-07 (alpha 1.4 on another build of the runtime, Lucia as Vicki, wardrobe
    /// OFF, some way into the story): the game asked to dress the lead in an outfit it had put
    /// together itself about twice a second without end, 2,802 times in half an hour, one outfit
    /// every 460 ms or two in turn. Each was answered with the look picked in F5, so the lead was
    /// dressed anew twice a second: a constant flicker. With the wardrobe ON the same outfit was
    /// left alone and the game stopped asking after a few more. So the game asks again for as
    /// long as the lead does not wear what it asked for; why it does so there and not in our own
    /// games is not known.
    ///
    /// Only an outfit the wardrobe ON would leave alone counts: one with a body to show that is
    /// not Lucia's own. Such an outfit asked for `INSIST_TIMES` times, each within `INSIST_GAP`
    /// of the time before and each replaced, is the game insisting.
    ///
    /// Test 1 (2026-12-07) switched the wardrobe ON at that point: the flicker stopped 9 times of
    /// 9, and the lead then wore the game's outfit, which was the look picked in F5 with one to
    /// three pieces exchanged, one of them the same every time (c3a087dc:69b66474, "back to
    /// orange bikini"): the game puts one clothing piece onto whatever the lead wears and asks
    /// until the lead wears it.
    fn insisted(&self, appearance: u64) -> u32 {
        if !self.wearing_ready() || settings::wardrobe(self.index) != Wardrobe::Off || !mem::u8(appearance as usize + 8).is_some_and(|k| k & 0xf == 3) {
            return 0;
        }
        let Some(filed) = mem::u32(appearance as usize + 4) else {
            return 0;
        };
        // What the menu's ON is for this lead.
        let on = if self.index == 0 { Wardrobe::Auto } else { Wardrobe::On };
        if self.worn_under(appearance, on, false).is_some() {
            return 0;
        }
        let now = std::time::Instant::now();
        let Ok(mut all) = INSIST.lock() else {
            return 0;
        };
        let seen = &mut all[self.index];
        seen.retain(|(_, when, _)| now.duration_since(*when) < INSIST_GAP);
        match seen.iter_mut().find(|(f, _, _)| *f == filed) {
            Some(entry) => {
                entry.1 = now;
                entry.2 = entry.2.saturating_add(1);
                entry.2
            }
            None => {
                if seen.len() < 16 {
                    seen.push((filed, now, 1));
                }
                1
            }
        }
    }

    /// What the outfit at `appearance` has that the worn look has not, and the other way round:
    /// for the log, when the game insists on it.
    fn against_worn(&self, appearance: u64) -> String {
        let text = |list: Vec<&(u32, u32)>| list.iter().map(|(c, w)| format!("{c:08x}:{w:08x}")).collect::<Vec<_>>().join(" ");
        match (look_pieces(appearance), look_pieces(self.look.load(Relaxed) as u64)) {
            (Some(theirs), Some(ours)) => format!(
                "it has, and the outfit picked in F5 has not: [{}]; the outfit picked in F5 has, and it has not: [{}]",
                text(theirs.iter().filter(|p| !ours.contains(p)).collect()),
                text(ours.iter().filter(|p| !theirs.contains(p)).collect())
            ),
            _ => "its pieces could not be read".to_string(),
        }
    }

    /// `worn` with the wardrobe as `mode`. When `allow_compose` is false (from `dress_called` /
    /// `insisted`), never calls `composer()` or logs to `GUARDED`.
    fn worn_under(&self, appearance: u64, mode: Wardrobe, allow_compose: bool) -> Option<u64> {
        if appearance < 0x1_0000 {
            return None;
        }
        let filed = mem::u32(appearance as usize + 4)?;
        let composed = mem::u8(appearance as usize + 8).is_some_and(|k| k & 0xf == 3);
        if !self.wearing_ready() {
            // The way back. Lucia's: a composed outfit that holds none of her own body (made
            // while she wore another character) is replaced by her own default look.
            //
            // Only once the lead has played as someone else (`settings::swapped`). Until then
            // nothing is read and nothing replaced: the game also makes outfits of Lucia's own
            // with only her head in them (20 of the 39 pieces of the whole one in the report of
            // 2026-12-06), and those hold none of the body parts either. And never one whose
            // pieces are all part of an outfit of hers seen this session with her body in it.
            //
            // Jason's (since alpha 1.4): he had none, and a save made while he played as Raul,
            // loaded with Jason as himself, showed him invisible (2026-12-06: the outfit on
            // record no longer fits him). There is no list of his body parts, so the outfit is
            // weighed against his own default look.
            let own = self.own_look.load(Relaxed) as u64;
            if !composed || own == 0 || !settings::swapped(self.index) {
                return None;
            }
            let pieces = look_pieces(appearance)?;
            if self.index == 0 {
                let own_core = self.own_core.lock().map(|o| o.clone()).unwrap_or_default();
                if is_lucias_own_outfit(&pieces, &own_core) || part_of_hers(&pieces) {
                    return None;
                }
                return Some(own);
            }
            // Seen 2026-12-06 on the save itself: the outfit the game puts together for Jason
            // as himself after he played as Raul holds 13 pieces, 7 of the 37 of his own default
            // look: his hair and clothes with no body under them. The same guard as for a worn
            // look: under two thirds of his own look's pieces, and his own default look is put
            // on in its place.
            let whole = look_pieces(own)?;
            let held = whole.iter().filter(|p| pieces.contains(p)).count();
            let bodiless = !whole.is_empty() && held * 3 < whole.len() * 2;
            let id = mem::u32(appearance as usize).unwrap_or(0);
            if allow_compose {
                if let Ok(mut said) = GUARDED.lock() {
                    if !said.contains(&(id, filed)) && said.len() < 4096 {
                        said.push((id, filed));
                        say(format_args!(
                            "{} wears: the game's outfit id {id:#010x} filed {filed:#010x} ({} pieces) holds {held} of his own default look's {}: {}",
                            self.name,
                            pieces.len(),
                            whole.len(),
                            if bodiless { "no body in it, his own default look is put on in its place" } else { "left as it is" }
                        ));
                    }
                }
            }
            return bodiless.then_some(own);
        }
        // The worn look itself (or our re-based composed look), asked for again: never replaced.
        let ours = self.look.load(Relaxed);
        if ours != 0 && mem::u64(appearance as usize).is_some() && mem::u64(appearance as usize) == mem::u64(ours) {
            return None;
        }
        if self.is_rebased_look(appearance) {
            return None;
        }
        // Test 12: an outfit of the game's with exactly the pieces of the look the lead wears is
        // that look, put together by the game itself (a state finished with only its base):
        // left as it is, also with the wardrobe OFF.
        if composed && mode == Wardrobe::Off {
            if let Some(pieces) = look_pieces(appearance) {
                let (held, of) = self.of_worn(&pieces);
                if of > 0 && held == of && pieces.len() == of {
                    return None;
                }
            }
        }
        if composed && mode != Wardrobe::Off {
            if allow_compose {
                self.ensure_profiles();
            }
            if let Some(pieces) = look_pieces(appearance) {
                let profile = self.char_profile.lock().map(|p| p.clone()).unwrap_or_default();
                let own_body = self.own_core.lock().map(|o| o.clone()).unwrap_or_default();
                let prev = self.prev_core.lock().map(|p| p.clone()).unwrap_or_default();
                let prev_opt = (!prev.is_empty()).then_some(prev.as_slice());
                let raw_base = registry_base_pieces(self.index);
                let verified_base = raw_base
                    .as_deref()
                    .and_then(|b| verify_registry_base(b, self.index, &profile, &own_body));
                let stale_base = if verified_base.is_none() { raw_base.as_deref() } else { None };
                let script_pieces = SCRIPT_PIECES.lock().map(|s| s.clone()).unwrap_or_default();
                let foreign_npc: Vec<u32> = self
                    .session_other_components
                    .lock()
                    .map(|s| {
                        s.iter()
                            .copied()
                            .filter(|c| script_pieces.binary_search(c).is_err())
                            .collect()
                    })
                    .unwrap_or_default();
                let action = classify_composed_outfit(
                    self.index,
                    mode,
                    &pieces,
                    &profile,
                    &own_body,
                    verified_base,
                    stale_base,
                    prev_opt,
                    &foreign_npc,
                );
                let id = mem::u32(appearance as usize).unwrap_or(0);
                let strip = settings::strip_pieces(self.index);
                let strip_hit = !strip.is_empty() && pieces.iter().any(|(c, _)| strip.contains(c));
                let without_strip = |list: &[(u32, u32)]| -> Pieces { list.iter().copied().filter(|(c, _)| !strip.contains(c)).collect() };
                match action {
                    OutfitAction::Allow => {
                        if !strip_hit {
                            return None;
                        }
                        let filtered = without_strip(&pieces);
                        let composed_info = if allow_compose && !filtered.is_empty() { self.compose_rebased(id, filed, &filtered) } else { None };
                        let out = composed_info.map_or(ours as u64, |(buf, _, _)| buf);
                        if allow_compose {
                            if let Ok(mut said) = GUARDED.lock() {
                                if !said.contains(&(id, filed)) && said.len() < 4096 {
                                    said.push((id, filed));
                                    let extra = composed_info.map_or_else(String::new, |(_, st, n)| format!(" (state {st:#x}, {n} in state)"));
                                    say(format_args!(
                                        "{} wears: outfit id {id:#010x} filed {filed:#010x} ({} pieces) stripped of the strip groups ({} pieces){extra}",
                                        self.name,
                                        pieces.len(),
                                        filtered.len()
                                    ));
                                }
                            }
                        }
                        return Some(out);
                    }
                    OutfitAction::StripForeignBody(stripped) => {
                        let stripped = if strip_hit { without_strip(&stripped) } else { stripped };
                        let composed_info = if allow_compose { self.compose_rebased(id, filed, &stripped) } else { None };
                        let out = composed_info.map_or(ours as u64, |(buf, _, _)| buf);
                        if allow_compose {
                            if let Ok(mut said) = GUARDED.lock() {
                                if !said.contains(&(id, filed)) && said.len() < 4096 {
                                    said.push((id, filed));
                                    let extra = composed_info.map_or_else(String::new, |(_, st, n)| format!(" (state {st:#x}, {n} in state)"));
                                    say(format_args!(
                                        "{} wears: outfit id {id:#010x} filed {filed:#010x} ({} pieces) held foreign body pieces: stripped to {} pieces{extra}",
                                        self.name,
                                        pieces.len(),
                                        stripped.len()
                                    ));
                                }
                            }
                        }
                        return Some(out);
                    }
                    OutfitAction::RebaseOntoCharacter(merged) => {
                        let merged = if strip_hit { without_strip(&merged) } else { merged };
                        let composed_info = if allow_compose { self.compose_rebased(id, filed, &merged) } else { None };
                        let out = composed_info.map_or(ours as u64, |(buf, _, _)| buf);
                        if allow_compose {
                            if let Ok(mut said) = GUARDED.lock() {
                                if !said.contains(&(id, filed)) && said.len() < 4096 {
                                    said.push((id, filed));
                                    let extra = composed_info.map_or_else(String::new, |(_, st, n)| format!(" (state {st:#x}, {n} in state)"));
                                    say(format_args!(
                                        "{} wears: outfit id {id:#010x} filed {filed:#010x} ({} pieces) re-based onto {}'s body ({} pieces){extra}",
                                        self.name,
                                        pieces.len(),
                                        settings::character(self.index).name,
                                        merged.len()
                                    ));
                                }
                            }
                        }
                        return Some(out);
                    }
                    OutfitAction::ReplaceWithWorn(reason) => {
                        if allow_compose {
                            if let Ok(mut said) = GUARDED.lock() {
                                if !said.contains(&(id, filed)) && said.len() < 4096 {
                                    said.push((id, filed));
                                    let core_hits = profile
                                        .core_pieces
                                        .iter()
                                        .filter(|(c, _)| pieces.iter().any(|(pc, _)| pc == c))
                                        .count();
                                    say(format_args!(
                                        "{} wears: the game's outfit id {id:#010x} filed {filed:#010x} ({} pieces) replaced ({reason}; core {core_hits}/{}): the worn look is put on in its place",
                                        self.name,
                                        pieces.len(),
                                        profile.core_pieces.len()
                                    ));
                                }
                            }
                        }
                        return Some(ours as u64);
                    }
                }
            }
        }
        // A look of kind 1 is one piece the game adds on top of what the ped wears, not an
        // outfit: its id and filed hash are the piece's component and variant (read on
        // 2026-12-06: c23382aa:79928467 and ee2e4ae4:79928467 while a stash bag was carried,
        // asked for some ten times a second; b991af9e:44e21c90 after a grenade, 2026-12-02).
        // It is left to the game. Every version up to alpha 1.1 put the whole worn look in its
        // place: the bag's straps did not show, and a lead in an outfit of the game's wardrobe
        // was back in the character's plain look and hair ("picking up a bag or using
        // parachute/body armour causes the clothes to change back", reported 2026-12-06).
        if mem::u8(appearance as usize + 8).is_some_and(|k| k & 0xf == 1) {
            let id = mem::u32(appearance as usize).unwrap_or(0);
            if allow_compose {
                if let Ok(mut said) = GUARDED.lock() {
                    if !said.contains(&(id, filed)) && said.len() < 4096 {
                        said.push((id, filed));
                        say(format_args!("{} wears: a piece the game adds by itself ({id:08x}:{filed:08x}, a look of kind 1) is left to the game", self.name));
                    }
                }
            }
            return None;
        }
        (filed as usize != self.filed.load(Relaxed)).then(|| self.look.load(Relaxed) as u64)
    }

    /// EXPERIMENTAL (alpha 1.5), "body: theirs": whether this lead is to be built from the
    /// character's own model, skeleton and all, where otherwise the lead keeps their own model
    /// and wears the character's look. Asked for the other kind (a man for Lucia, a woman for
    /// Jason): on the lead's own skeleton such a look has stretched hands (2026-12-07). What it
    /// costs is not known yet; expected: the game's wardrobe does not fit (every outfit it
    /// puts together is replaced by the look picked), and what the game does by the lead's
    /// model may not happen. Takes effect when the ped is next built (a load). No side effects.
    fn body_theirs(&self) -> bool {
        let key = settings::character(self.index).key;
        settings::body_theirs(self.index)
            && key != 0
            // Never the other lead's model: a ped of it is that lead's.
            && !settings::LEAD_KEYS.contains(&key)
            && !settings::restore()
            && self.other.load(Relaxed) == key
            && self.status.load(Relaxed) == READY
            && self.other_number.load(Relaxed) != NO_MODEL as usize
    }

    /// "Body: theirs": the look to put on a ped of the character's model in place of
    /// `appearance`: the look picked, unless what is asked for is that look, one of the
    /// character's own ordinary looks (the game's own ped of that character keeps its looks),
    /// or a single piece the game adds.
    fn body_worn(&self, appearance: u64) -> Option<u64> {
        let look = self.look.load(Relaxed) as u64;
        if look == 0 || appearance < 0x1_0000 {
            return None;
        }
        if mem::u64(appearance as usize) == mem::u64(look as usize) {
            return None;
        }
        let kind = mem::u8(appearance as usize + 8)? & 0xf;
        let filed = mem::u32(appearance as usize + 4)?;
        if kind == 1 || (kind == 4 && filed as usize == self.filed.load(Relaxed)) {
            return None;
        }
        // Test 26 (2026-12-09): a story script that re-dresses the lead over and over (the pendant
        // loop) made the lead flicker with Body: Theirs, with the wardrobe on or off: this path
        // replaced every outfit. Now as on the lead's own body: with the wardrobe on, the game's
        // composed outfits go on; with it off, an outfit the game composed that already is the
        // picked look piece for piece (what test 18's fit at the merge makes of it) is left alone.
        // Test 29: the wardrobe setting is not followed here any more: the game's own wardrobe
        // outfits are made of the lead's clothing, which does not fit another model (the user saw
        // Jason on Raul's body invisible with the wardrobe on, 2026-12-09). On a character's own
        // body the lead always wears the character's outfits; only the no-flicker rule stays.
        if kind == 3 {
            if let Some(pieces) = look_pieces(appearance) {
                let (held, of) = self.of_worn(&pieces);
                if of > 0 && held == of && pieces.len() == of {
                    return None;
                }
            }
        }
        Some(look)
    }

    /// "Body: theirs": has the game load the look's files for the character's own model, once
    /// a session.
    fn body_files(&self) {
        if self.body_asked.swap(true, Relaxed) {
            return;
        }
        ask_files(self.other_number.load(Relaxed) as u32, self.files_look());
        say(format_args!(
            "{} wears: body: theirs (experimental): the look's files were asked for, for {}'s own model {}",
            self.name,
            settings::character(self.index).name,
            self.other_number.load(Relaxed)
        ));
    }
    /// "Swap places" (alpha 1.3): whether peds of the character this lead plays as are to be
    /// shown as the lead. No side effects: the character is taken elsewhere. Seen working on
    /// 2026-12-06 for Vicki (chapter 2) and Mandy (chapter 1), also while Jason was played:
    /// the game built and dressed the character's ped in one of its ordinary looks, and with
    /// the lead's own default look in its place the ped showed as Lucia.
    fn played(&self) -> bool {
        let key = settings::character(self.index).key;
        settings::swap_places() && !settings::body_theirs(self.index) && key != 0 && !settings::restore() && self.other.load(Relaxed) == key && self.status.load(Relaxed) == READY
    }

    /// "Swap places": the look to put on a ped of the character this lead plays as, in place of
    /// `appearance`: the lead's own default look. Only one of a model's ordinary looks (kind 4)
    /// is replaced, and never the lead's own look again; an outfit the game composed (kind 3)
    /// and a single piece it adds (kind 1) are left as they are.
    fn stand_in(&self, appearance: u64) -> Option<u64> {
        let own = self.own_look.load(Relaxed) as u64;
        if own == 0 || appearance < 0x1_0000 {
            return None;
        }
        if mem::u8(appearance as usize + 8)? & 0xf != 4 || mem::u32(appearance as usize + 4)? == mem::u32(own as usize + 4)? {
            return None;
        }
        Some(own)
    }

    /// "Swap places": has the game load the lead's own look's files for the character's model,
    /// once a session.
    fn stand_in_files(&self) {
        let (number, own) = (self.other_number.load(Relaxed), self.own_look.load(Relaxed));
        if number == NO_MODEL as usize || own == 0 || self.stand_in_asked.swap(true, Relaxed) {
            return;
        }
        ask_files(number as u32, own);
        say(format_args!(
            "swap places: {}'s own look's files were asked for, for {}'s model {number}",
            self.name,
            settings::character(self.index).name
        ));
    }

    /// How many pieces of the look the lead wears `pieces` holds, and how many that look has.
    fn of_worn(&self, pieces: &[(u32, u32)]) -> (usize, usize) {
        match self.wearing_pieces.lock() {
            Ok(worn) => (worn.iter().filter(|p| pieces.contains(p)).count(), worn.len()),
            Err(_) => (0, 0),
        }
    }

    /// Reads the pieces of the look the lead now wears, for the guard, and writes them down.
    fn note_pieces(&self, look: usize, _who: &str) {
        let pieces = look_pieces(look as u64).unwrap_or_default();
        if let Ok(mut held) = self.wearing_pieces.lock() {
            *held = pieces;
        }
    }
}
/// The lead whose model record is `record`, if the game's map has that lead yet.
fn lead_of_record(record: u64) -> Option<&'static Lead> {
    LEADS.iter().find(|l| l.known() && l.record.load(Relaxed) as u64 == record)
}

static PLACES_SAID: AtomicU64 = AtomicU64::new(0);

/// "Swap places": a ped of the character a lead plays as is dressed (`ped` its address) or built
/// (`ped` 0): the appearance in `rdx` is replaced by the lead's own default look where
/// [`Lead::stand_in`] says so. Every request is written down, the first 3000 of a run.
fn swap_in(lead: &Lead, regs: &mut Regs, what: &str, ped: u64) {
    let appearance = regs.rdx;
    let stand_in = lead.stand_in(appearance);
    if stand_in.is_some() {
        lead.stand_in_files();
    }
    if PLACES_SAID.fetch_add(1, Relaxed) < 3000 {
        let who = settings::character(lead.index).name;
        if appearance < 0x1_0000 {
            say(format_args!("swap places: a ped of {who}'s model is {what} with no look given: left as it is (ped {ped:#x})"));
        } else {
            say(format_args!(
                "swap places: a ped of {who}'s model is {what} {} (look id {:#010x} filed {:#010x} kind {:#010x}; ped {ped:#x}; asked from game+{:#x})",
                if stand_in.is_some() { format!("as {}, in {}'s own default look", lead.name, lead.name) } else { "in a look left as it is".to_string() },
                mem::u32(appearance as usize).unwrap_or(0),
                mem::u32(appearance as usize + 4).unwrap_or(0),
                mem::u32(appearance as usize + 8).unwrap_or(0),
                regs.ret.wrapping_sub(BASE.load(Relaxed) as u64)
            ));
        }
    }
    if let Some(own) = stand_in {
        regs.rdx = own;
    }
}

/// Counts a model's looks filed under `filed` (0 if none).
fn count_looks(number: u32, filed: u32) -> usize {
    let mut count = 0;
    let mut first = 0u32;
    while filed != 0 && count < MOST_LOOKS {
        let (look, under) = look_of(number, count);
        let id = u32::from_le_bytes([look[0], look[1], look[2], look[3]]);
        if under != filed || (count > 0 && id == first) {
            break;
        }
        if count == 0 {
            first = id;
        }
        count += 1;
    }
    count
}

/// Samples up to 8 evenly-spaced looks of `number` to inspect their components.
fn sample_model_looks(number: u32, filed: u32, count: usize) -> Vec<Pieces> {
    if count == 0 {
        return Vec::new();
    }
    let indices: Vec<usize> = if count <= 8 {
        (0..count).collect()
    } else {
        (0..8).map(|i| i * (count - 1) / 7).collect()
    };
    let mut samples = Vec::with_capacity(indices.len());
    for idx in indices {
        let (look, under) = look_of(number, idx);
        if filed != 0 && under != filed {
            continue;
        }
        if let Some(p) = look_pieces_quiet(look.as_ptr() as u64).filter(|p| !p.is_empty()) {
            samples.push(p);
        }
    }
    samples
}

/// Read-only read of the lead's live `BASE` slot pieces from the game's outfit registry
/// (uses only `mem::u32`/`mem::u64`, zero locks, zero game calls).
fn registry_base_pieces(lead_index: usize) -> Option<Pieces> {
    let target_key = *LEAD_IDENTITY.get(lead_index)?;
    let records = mem::u64(at(REG_RECORDS))? as usize;
    let count = (mem::u32(at(REG_RECORDS_COUNT))? & 0xffff) as usize;
    if records < 0x1_0000 || count > 8 {
        return None;
    }
    let mut base_handle = None;
    for i in 0..count {
        let rec = records + i * REG_RECORD_SIZE;
        if mem::u32(rec)? != target_key {
            continue;
        }
        let slots_at = mem::u64(rec + 0x10)? as usize;
        let slots_count = (mem::u32(rec + 0x18)? & 0xffff) as usize;
        if slots_at < 0x1_0000 || slots_count > 64 {
            return None;
        }
        for j in 0..slots_count {
            let slot = slots_at + j * 16;
            if mem::u32(slot)? == REG_BASE_NAME {
                base_handle = mem::u32(slot + 4);
                break;
            }
        }
        break;
    }
    let handle = base_handle?;
    let index = (handle & 0xffff) as usize;
    if index >= mem::u32(at(REG_STATES_COUNT))? as usize {
        return None;
    }
    let st = at(REG_STATES) + index * REG_STATE_SIZE;
    if (mem::u32(st + 0x78)? & 0xffff) != (handle >> 16) {
        return None;
    }
    let piece_count = mem::u32(st + 0x4c)? as usize;
    if piece_count == 0 {
        return Some(Vec::new());
    }
    if piece_count > 255 {
        return None;
    }
    let pairs = mem::u64(st + 0x50)? as usize;
    if pairs < 0x1_0000 {
        return None;
    }
    (0..piece_count)
        .map(|i| Some((mem::u32(pairs + i * 8)?, mem::u32(pairs + i * 8 + 4)?)))
        .collect()
}

/// Builds a component profile for a character from up to 8 sampled looks and their selected look.
fn build_char_profile(sampled_looks: &[Pieces], current_look: &Pieces) -> CharProfile {
    let mut all_components: Vec<u32> = current_look.iter().map(|&(c, _)| c).collect();
    for look in sampled_looks {
        all_components.extend(look.iter().map(|&(c, _)| c));
    }
    all_components.sort_unstable();
    all_components.dedup();

    let (core_pieces, has_core) = if sampled_looks.len() >= 2 {
        let threshold = (sampled_looks.len() * 2).div_ceil(3);
        let mut counts: Vec<(u32, usize, u32)> = Vec::new();
        for look in sampled_looks {
            let mut seen_in_look: Vec<u32> = Vec::with_capacity(look.len());
            for &(c, v) in look {
                if seen_in_look.contains(&c) {
                    continue;
                }
                seen_in_look.push(c);
                match counts.iter_mut().find(|x| x.0 == c) {
                    Some(entry) => entry.1 += 1,
                    None => counts.push((c, 1, v)),
                }
            }
        }
        let mut core = Vec::new();
        // Keep current_look's ordering and variants first for qualifying core components.
        for &(c, v) in current_look {
            if counts.iter().any(|&(cc, n, _)| cc == c && n >= threshold) && !core.iter().any(|&(x, _)| x == c) {
                core.push((c, v));
            }
        }
        for &(c, n, first_v) in &counts {
            if n >= threshold && !core.iter().any(|&(x, _)| x == c) {
                core.push((c, first_v));
            }
        }
        if core.len() >= 12 {
            (core, true)
        } else {
            (current_look.clone(), false)
        }
    } else {
        (current_look.clone(), false)
    };

    CharProfile {
        all_components,
        core_pieces,
        look_pieces: current_look.clone(),
        has_core,
        look_len: current_look.len(),
    }
}

/// Builds the lead's own majority body component hash set across their looks.
/// Requires >= 2 sampled looks to avoid misclassifying a single look's clothes as body parts;
/// for Lucia, `LUCIA_BODY` is always included.
fn build_own_core(lead_index: usize, sampled_looks: &[Pieces]) -> Vec<u32> {
    let mut core = Vec::new();
    if sampled_looks.len() >= 2 {
        let threshold = (sampled_looks.len() * 2).div_ceil(3);
        let mut counts: Vec<(u32, usize)> = Vec::new();
        for look in sampled_looks {
            let mut seen_in_look: Vec<u32> = Vec::with_capacity(look.len());
            for &(c, _) in look {
                if seen_in_look.contains(&c) {
                    continue;
                }
                seen_in_look.push(c);
                match counts.iter_mut().find(|x| x.0 == c) {
                    Some(entry) => entry.1 += 1,
                    None => counts.push((c, 1)),
                }
            }
        }
        for &(c, n) in &counts {
            if n >= threshold {
                core.push(c);
            }
        }
    }
    if lead_index == 0 {
        core.extend_from_slice(&LUCIA_BODY);
    }
    core.sort_unstable();
    core.dedup();
    core
}

/// Verifies that the registry's `BASE` slot genuinely holds the currently worn character's body
/// (rather than Lucia/Jason's or a previous character's body from before a save & load).
fn verify_registry_base<'a>(
    base: &'a [(u32, u32)],
    lead_index: usize,
    profile: &CharProfile,
    own_body: &[u32],
) -> Option<&'a [(u32, u32)]> {
    if base.len() < 12 || profile.all_components.is_empty() {
        return None;
    }
    if lead_index == 0
        && base
            .iter()
            .any(|&(c, _)| LUCIA_BODY.contains(&c) && profile.all_components.binary_search(&c).is_err())
    {
        return None;
    }
    if own_body.len() >= 12 {
        let foreign_own = base
            .iter()
            .filter(|&&(c, _)| own_body.binary_search(&c).is_ok() && profile.all_components.binary_search(&c).is_err())
            .count();
        if foreign_own >= 4 {
            return None;
        }
    }
    let in_all = base
        .iter()
        .filter(|&&(c, _)| profile.all_components.binary_search(&c).is_ok())
        .count();
    if in_all * 2 < base.len() {
        return None;
    }
    if profile.has_core && !profile.core_pieces.is_empty() {
        let core_hits = profile
            .core_pieces
            .iter()
            .filter(|&&(c, _)| base.iter().any(|&(bc, _)| bc == c))
            .count();
        if core_hits * 100 < profile.core_pieces.len() * 65 {
            return None;
        }
    }
    Some(base)
}

/// Merges extracted game/story `clothes` onto `char_base`, letting `clothes` replace any
/// matching component slot from `char_base`.
fn merge_clothes_onto_base(char_base: &[(u32, u32)], clothes: &[(u32, u32)]) -> Pieces {
    let mut merged: Pieces = char_base
        .iter()
        .copied()
        .filter(|(c, _)| !clothes.iter().any(|(cc, _)| cc == c))
        .collect();
    merged.extend_from_slice(clothes);
    merged
}

/// Strips the original lead's body components (and `v == 0` preset/group expander macros that
/// `ADD_PIECE` would re-expand back into Lucia/Jason's full preset) from an overlay state before
/// the game merges and streams it onto the swapped character's verified base, preserving shared
/// character pieces and mission clothes. Returns `None` for normal small overlays.
fn strip_foreign_overlay_pieces(
    lead_index: usize,
    overlay: &[(u32, u32)],
    profile: &CharProfile,
    own_body: &[u32],
) -> Option<Pieces> {
    if overlay.len() < 6 || profile.all_components.is_empty() {
        return None;
    }
    let in_char = |c: u32| profile.all_components.binary_search(&c).is_ok();
    let is_lucia_only = |c: u32| lead_index == 0 && LUCIA_BODY.contains(&c) && !in_char(c);
    let is_own_only = |c: u32| (own_body.binary_search(&c).is_ok() || is_lucia_only(c)) && !in_char(c);

    let foreign_lucia_hits = overlay.iter().filter(|&&(c, v)| v != 0 && is_lucia_only(c)).count();
    let foreign_own_hits = overlay.iter().filter(|&&(c, v)| v != 0 && is_own_only(c)).count();
    if !((lead_index == 0 && foreign_lucia_hits >= 3) || foreign_own_hits >= 6) {
        return None;
    }

    let cleaned: Pieces = overlay.iter().copied().filter(|&(c, v)| v != 0 && !is_own_only(c)).collect();
    if !cleaned.is_empty() && cleaned.len() < overlay.len() {
        Some(cleaned)
    } else {
        None
    }
}

/// Decides how a composed (`kind == 3`) game outfit should be applied to the worn character.
fn classify_composed_outfit(
    lead_index: usize,
    mode: Wardrobe,
    pieces: &[(u32, u32)],
    profile: &CharProfile,
    own_body: &[u32],
    verified_base: Option<&[(u32, u32)]>,
    stale_base: Option<&[(u32, u32)]>,
    prev_core: Option<&[u32]>,
    foreign_npc: &[u32],
) -> OutfitAction {
    if mode == Wardrobe::Off {
        return OutfitAction::ReplaceWithWorn("wardrobe off");
    }
    let in_char = |c: u32| profile.all_components.binary_search(&c).is_ok();
    let is_lucia_only = |c: u32| lead_index == 0 && LUCIA_BODY.contains(&c) && !in_char(c);
    let is_own_only = |c: u32| (own_body.binary_search(&c).is_ok() || is_lucia_only(c)) && !in_char(c);
    let is_foreign_npc = |c: u32| !in_char(c) && foreign_npc.binary_search(&c).is_ok();

    let foreign_lucia_hits = pieces.iter().filter(|&&(c, _)| is_lucia_only(c)).count();
    let foreign_own_hits = pieces.iter().filter(|&&(c, _)| is_own_only(c)).count();

    let has_char_body = if let Some(base) = verified_base.filter(|b| b.len() >= 12) {
        let base_held = base.iter().filter(|&&(bc, _)| pieces.iter().any(|&(pc, _)| pc == bc)).count();
        base_held * 4 >= base.len() * 3 && pieces.len() >= base.len()
    } else if profile.has_core && profile.core_pieces.len() >= 12 {
        let core_held = profile
            .core_pieces
            .iter()
            .filter(|&&(cc, _)| pieces.iter().any(|&(pc, _)| pc == cc))
            .count();
        core_held * 4 >= profile.core_pieces.len() * 3 && pieces.len() >= profile.core_pieces.len()
    } else if profile.look_len > 0 {
        let of = profile.look_len;
        let all_held = pieces.iter().filter(|&&(pc, _)| in_char(pc)).count();
        all_held * 20 >= of * 9 && (pieces.len() * 4 >= of * 3 || pieces.len() >= 25)
    } else {
        false
    };

    if has_char_body {
        let foreign_npc_hits = pieces.iter().filter(|&&(c, _)| is_foreign_npc(c)).count();
        let clean = if lead_index == 0 {
            foreign_lucia_hits == 0 && foreign_npc_hits == 0
        } else {
            foreign_own_hits < 4 && foreign_npc_hits == 0
        };
        if clean {
            return OutfitAction::Allow;
        }
        let stripped: Pieces = pieces
            .iter()
            .copied()
            .filter(|&(c, _)| !is_own_only(c) && !is_foreign_npc(c))
            .collect();
        if stripped.is_empty() {
            return OutfitAction::ReplaceWithWorn("hybrid strip empty");
        }
        return OutfitAction::StripForeignBody(stripped);
    }

    let char_base: &[(u32, u32)] = verified_base.unwrap_or(if !profile.look_pieces.is_empty() {
        &profile.look_pieces
    } else {
        &profile.core_pieces
    });
    let is_lead_body = (lead_index == 0 && (foreign_lucia_hits >= 3 || foreign_own_hits >= 6))
        || (lead_index == 1 && foreign_own_hits >= 6);
    if is_lead_body {
        let clothes: Pieces = pieces
            .iter()
            .copied()
            .filter(|&(c, _)| own_body.binary_search(&c).is_err() && !(lead_index == 0 && LUCIA_BODY.contains(&c)) && !is_foreign_npc(c))
            .collect();
        if clothes.is_empty() {
            return OutfitAction::ReplaceWithWorn("lead body with no clothes");
        }
        if char_base.is_empty() {
            return OutfitAction::ReplaceWithWorn("no character base for re-base");
        }
        return OutfitAction::RebaseOntoCharacter(merge_clothes_onto_base(char_base, &clothes));
    }

    if let Some(sb) = stale_base.filter(|sb| sb.len() >= 10) {
        let sb_held = sb.iter().filter(|&&(bc, _)| pieces.iter().any(|&(c, _)| c == bc)).count();
        if sb_held * 10 >= sb.len() * 7 {
            let clothes: Pieces = pieces
                .iter()
                .copied()
                .filter(|&(c, v)| !sb.iter().any(|&(bc, bv)| bc == c && bv == v) && !is_foreign_npc(c))
                .collect();
            if !clothes.is_empty() && !char_base.is_empty() {
                return OutfitAction::RebaseOntoCharacter(merge_clothes_onto_base(char_base, &clothes));
            }
            return OutfitAction::ReplaceWithWorn("previous character base");
        }
    }

    if let Some(pc) = prev_core.filter(|pc| pc.len() >= 12) {
        let prev_held = pc.iter().filter(|c| pieces.iter().any(|&(p, _)| p == **c)).count();
        if prev_held * 10 >= pc.len() * 7 {
            return OutfitAction::ReplaceWithWorn("previous character base");
        }
    }

    OutfitAction::ReplaceWithWorn("bodiless")
}

/// Whether `pieces` holds Lucia's own body (avoiding 1-hit false positives on other female NPCs).
fn is_lucias_own_outfit(pieces: &[(u32, u32)], own_core: &[u32]) -> bool {
    let lb_hits = pieces.iter().filter(|(c, _)| LUCIA_BODY.contains(c)).count();
    if lb_hits >= 4 {
        return true;
    }
    if own_core.len() >= 12 {
        let own_hits = own_core.iter().filter(|c| pieces.iter().any(|(pc, _)| pc == *c)).count();
        if own_hits * 3 >= own_core.len() * 2 {
            return true;
        }
    }
    false
}

/// Whether every one of `pieces` is in an outfit read this session that holds Lucia's own body:
/// a part of her own outfit (her head alone, for one), not an outfit made as someone else.
fn part_of_hers(pieces: &[(u32, u32)]) -> bool {
    let Ok(seen) = PIECES_SEEN.lock() else {
        return false;
    };
    seen.iter().any(|(_, whole)| {
        whole.as_ref().is_some_and(|w| {
            w.iter().filter(|(c, _)| LUCIA_BODY.contains(c)).count() >= 4 && pieces.iter().all(|p| w.contains(p))
        })
    })
}

/// A look's pieces as text for the log: `component:wardrobe` in hex.
fn shown(pieces: &[(u32, u32)]) -> String {
    pieces.iter().map(|(c, w)| format!("{c:08x}:{w:08x}")).collect::<Vec<_>>().join(" ")
}

/// Reads the pieces of the look at `asked` (`{component, wardrobe}` pairs) via the game's
/// composer without logging (used when sampling multiple looks).
fn look_pieces_quiet(asked: u64) -> Option<Pieces> {
    look_pieces_inner(asked, false)
}

/// The pieces of the look at `asked` ({component, wardrobe} pairs), opened with the game's own
/// composer under its lock: a state of our own, emptied, the look added, its entry read (the
/// count at `+0x4c`, the pairs behind `+0x50`), the state emptied and given back. Kept for the
/// session by look id and filed hash, and written to the log the first time. `None`: the look
/// could not be read.
fn look_pieces(asked: u64) -> Option<Pieces> {
    look_pieces_inner(asked, true)
}

fn look_pieces_inner(asked: u64, log_first: bool) -> Option<Pieces> {
    let (Some(id), Some(filed)) = (mem::u32(asked as usize), mem::u32(asked as usize + 4)) else {
        return None;
    };
    if let Ok(seen) = PIECES_SEEN.lock() {
        if let Some((_, pieces)) = seen.iter().find(|s| s.0 == (id, filed)) {
            return pieces.clone();
        }
    }
    type Alloc = unsafe extern "C" fn(*mut u32, *mut u8, u8);
    type OnState = unsafe extern "C" fn(u32);
    type AddLook = unsafe extern "C" fn(u32, *const u8, u8, u32) -> u8;
    type Get = unsafe extern "C" fn(u32) -> u64;
    type Lock = unsafe extern "C" fn(usize);
    // SAFETY: the game's routines (see playermodel.rs), with the arguments read for them.
    let (alloc, release, clear, add_look, get, lock, unlock): (Alloc, OnState, OnState, AddLook, Get, Lock, Lock) = unsafe {
        (
            std::mem::transmute(at(0x01ad_8d40)),
            std::mem::transmute(at(0x01ad_8a70)),
            std::mem::transmute(at(0x0277_50b0)),
            std::mem::transmute(at(0x0277_5560)),
            std::mem::transmute(at(0x0277_2490)),
            std::mem::transmute(at(0x0000_4b40)),
            std::mem::transmute(at(0x04d9_dab0)),
        )
    };
    let the_lock = at(0x0789_5ab8);
    let (mut state, mut reused) = (0u32, 0u8);
    let mut pieces: Option<Pieces> = None;
    // SAFETY: on the game's own thread, at a request to dress a lead; the lock is taken and
    // left as the game's composing routine does, and the state is ours until given back.
    unsafe {
        lock(the_lock);
        alloc(&mut state, &mut reused, 1);
        if state != 0 && state != u32::MAX {
            clear(state);
            add_look(state, asked as *const u8, 0, 0);
            let entry = get(state) as usize;
            if entry >= 0x1_0000 {
                if let (Some(count), Some(pairs)) = (mem::u32(entry + 0x4c).filter(|n| *n <= 128), mem::u64(entry + 0x50)) {
                    pieces = (0..count as usize)
                        .map(|i| Some((mem::u32(pairs as usize + i * 8)?, mem::u32(pairs as usize + i * 8 + 4)?)))
                        .collect();
                }
            }
            clear(state);
            release(state);
        }
        unlock(the_lock);
    }
    if log_first {
        say(format_args!(
            "pieces of look id {id:#010x} filed {filed:#010x} kind {:#010x}: {}",
            mem::u32(asked as usize + 8).unwrap_or(0),
            match &pieces {
                Some(p) => {
                    let lb_hits = p.iter().filter(|(c, _)| LUCIA_BODY.contains(c)).count();
                    format!("{} (LUCIA_BODY hits: {lb_hits}): {}", p.len(), shown(p))
                }
                None => "could not be read".to_string(),
            }
        ));
    }
    if pieces.as_ref().is_some_and(|p| !p.is_empty()) {
        if let Ok(mut seen) = PIECES_SEEN.lock() {
            if seen.len() < 4096 {
                seen.push(((id, filed), pieces.clone()));
            }
        }
    }
    pieces
}
/// The game's composer, as the base skin calls it (addresses read on 2026-12-02 and 03; the
/// test builds 0.5.3 to 0.5.6 made looks with it): a state is given (`alloc`) and given back
/// (`release`), emptied (`clear`), has one piece added (`add`); its entry (`entry_of`: the
/// look's 12 bytes at `+0`, the count of pieces at `+0x4c`, the pairs behind `+0x50`) is
/// recomputed (`recompute`) and made into a look (`make`). All under the game's lock for it.
struct Composer {
    alloc: unsafe extern "C" fn(*mut u32, *mut u8, u8),
    release: unsafe extern "C" fn(u32),
    clear: unsafe extern "C" fn(u32),
    add: unsafe extern "C" fn(*const u32, u32, u8, u8) -> u8,
    entry_of: unsafe extern "C" fn(u32) -> u64,
    recompute: unsafe extern "C" fn(u64),
    make: unsafe extern "C" fn(*mut u8, u64, u8, *const u8, *const u8, *const u8),
    lock: unsafe extern "C" fn(usize),
    unlock: unsafe extern "C" fn(usize),
    the_lock: usize,
}

fn composer() -> Composer {
    // SAFETY: the game's routines named above, each with the signature read for it.
    unsafe {
        Composer {
            alloc: std::mem::transmute(at(0x01ad_8d40)),
            release: std::mem::transmute(at(0x01ad_8a70)),
            clear: std::mem::transmute(at(0x0277_50b0)),
            add: std::mem::transmute(at(0x01d8_e120)),
            entry_of: std::mem::transmute(at(0x0277_2490)),
            recompute: std::mem::transmute(at(0x0277_43b0)),
            make: std::mem::transmute(at(0x007a_0e80)),
            lock: std::mem::transmute(at(0x0000_4b40)),
            unlock: std::mem::transmute(at(0x04d9_dab0)),
            the_lock: at(0x0789_5ab8),
        }
    }
}

#[repr(C, align(16))]
struct Sixteen([u8; 16]);

fn wears_said(lead: &Lead, what: &str, appearance: u64, ped: u64, asker: u64) {
    let n = WEARS_SAID.fetch_add(1, Relaxed);
    if n >= 20_000 {
        return;
    }
    say(format_args!(
        "{} wears: {what} (look id {:#010x} filed {:#010x} kind {:#010x}; ped {ped:#x}; asked from game+{:#x}; time {})",
        lead.name,
        mem::u32(appearance as usize).unwrap_or(0),
        mem::u32(appearance as usize + 4).unwrap_or(0),
        mem::u32(appearance as usize + 8).unwrap_or(0),
        asker.wrapping_sub(BASE.load(Relaxed) as u64),
        n + 1
    ));
}

/// The characters the leads wear are taken, and their looks' files asked for, at the first
/// request to dress or build ANY ped, not only one of a lead's own model. The built-in mod and
/// alpha 4.0 did so (their `wears_ready` ran before the ped was looked at); 0.5.0 to alpha 1.0
/// took a character when the lead's own ped was first built, and the game then put the save's
/// outfit together half a second later from a look not loaded yet: 13, then 20 of Vicki's 35
/// pieces, no body, the wardrobe's things lost (own tests of 2026-12-05: the same save gave 37
/// pieces under the built-in mod and alpha 4.0, 22 under alpha 1.0).
fn ready_early() {
    if settings::restore() {
        return;
    }
    for lead in &LEADS {
        let key = settings::character(lead.index).key;
        // Only once both models are in the game's map before `tick()` starts: live character
        // changes afterward run from `tick()`, never mid-dress or mid-state-apply.
        if TICKS.load(Relaxed) == 0 && key != 0 && lead.other.load(Relaxed) != key && lead.known() && lookup(key).is_some() {
            let _ = lead.wearing();
        }
        lead.skin_again();
    }
}

/// Entry of the routine that dresses a ped that exists: `rcx` the ped, `rdx` the appearance.
unsafe extern "C" fn outfit_entered(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    if regs.rcx < 0x1_0000 {
        return;
    }
    ready_early();
    let record = mem::u64(regs.rcx as usize + 0x20);
    let Some(lead) = record.and_then(lead_of_record) else {
        // "Body: theirs": a ped of the character's own model, which the lead is built from.
        if let Some(lead) = record.and_then(|r| LEADS.iter().find(|l| l.body_theirs() && r != 0 && l.other_record.load(Relaxed) as u64 == r)) {
            if let Some(look) = lead.body_worn(regs.rdx) {
                lead.body_files();
                wears_said(lead, "body: theirs: dressed in the look picked", regs.rdx, regs.rcx, regs.ret);
                regs.rdx = look;
            }
            return;
        }
        // "Swap places": a ped of the character a lead plays as.
        if let Some(lead) = record.and_then(|r| LEADS.iter().find(|l| l.played() && r != 0 && l.other_record.load(Relaxed) as u64 == r)) {
            let ped = regs.rcx;
            swap_in(lead, regs, "dressed", ped);
        }
        return;
    };
    let wearing = lead.wearing_ready();
    game_view_at_dress(lead, regs.rdx);
    match lead.worn(regs.rdx) {
        Some(look) => {
            lead.files_this_session(look);
            let label = if !wearing {
                "dressed in their own default look"
            } else if look != lead.look.load(Relaxed) as u64 {
                "dressed in re-based game outfit"
            } else {
                "dressed in the other look"
            };
            wears_said(lead, label, regs.rdx, regs.rcx, regs.ret);
            regs.rdx = look;
        }
        None if wearing => wears_said(lead, "dressed in a look left as it is", regs.rdx, regs.rcx, regs.ret),
        None => {}
    }
}

/// RESEARCH (test 3, 2026-12-07; only writes to the log): who in the game asked for a lead to be
/// dressed. The wrapper that holds our call site (`game+0x19e4e60`) is called from 18 places;
/// its own return address stands 0xa8 above the stack pointer it has at the site (three pushes
/// and `sub rsp, 0x90`), and that stack pointer is the address just above `Regs::ret`. Each
/// caller is named with the first request it makes, and again at its 2nd, 6th, 50th and 500th.
///
/// Test 5: two steps further. Seen 2026-12-07: everything the in-game wardrobe did came from
/// `game+0x2778386`, in `0x27782f0` ("dress this ped in what a wardrobe state holds": five
/// pushes and `sub rsp, 0x80`, so its return address stands 0xa8 above its stack pointer).
/// `0x27782f0` is called from 12 places, most of them reached only through pointers; each one's
/// own return address stands `APPLIERS[..].1` above its stack pointer (pushes and `sub rsp`
/// read from the code).
static WATCHED: Mutex<Vec<([u64; 3], u8, u32)>> = Mutex::new(Vec::new());
/// The return addresses into the 12 callers of `0x27782f0`, each with the size of its frame.
const APPLIERS: [(u64, usize); 12] = [
    (0x277_2214, 0x88),
    (0x279_92a8, 0x68),
    (0x27c_5a31, 0x98),
    (0x27c_5bf8, 0x88),
    (0x27c_5f0a, 0x88),
    (0x384_fe08, 0x88),
    (0x385_057a, 0xa8),
    (0x385_088c, 0xa8),
    (0x3c4_3c98, 0x68),
    (0x3eb_92a7, 0xe8),
    (0x4ae_e90b, 0x88),
    (0x5b9_52ed, 0x78),
];

fn watch(lead: &Lead, regs: &Regs) {
    let base = BASE.load(Relaxed) as u64;
    // The wrapper's stack pointer at our site, and its own return address.
    let frame = std::ptr::from_ref(regs) as usize + std::mem::size_of::<Regs>();
    let Some(first) = mem::u64(frame + 0xa8).map(|a| a.wrapping_sub(base)) else {
        return;
    };
    let mut from = [first, 0, 0];
    if first == 0x277_8386 {
        // The stack pointer of 0x27782f0 at its call of the wrapper, then of its caller.
        let second = frame + 0xa8 + 8;
        if let Some(back) = mem::u64(second + 0xa8).map(|a| a.wrapping_sub(base)) {
            from[1] = back;
            if let Some((_, size)) = APPLIERS.iter().find(|(ret, _)| *ret == back) {
                from[2] = mem::u64(second + 0xa8 + 8 + size).map_or(0, |a| a.wrapping_sub(base));
            }
        }
    }
    let kind = mem::u8(regs.rdx as usize + 8).unwrap_or(0) & 0xf;
    let Ok(mut seen) = WATCHED.lock() else {
        return;
    };
    let times = match seen.iter_mut().find(|(f, k, _)| *f == from && *k == kind) {
        Some(entry) => {
            entry.2 = entry.2.saturating_add(1);
            entry.2
        }
        None => {
            if seen.len() >= 256 {
                return;
            }
            seen.push((from, kind, 1));
            1
        }
    };
    if matches!(times, 1 | 2 | 6 | 50 | 500) {
        let name = |a: u64| if a < 0x1000_0000 { format!("game+{a:#x}") } else { "outside the game (the mod itself: an outfit picked in F5)".to_string() };
        let mut who = name(from[0]);
        for further in &from[1..] {
            if *further != 0 {
                who.push_str(" <- ");
                who.push_str(&name(*further));
            }
        }
        say(format_args!(
            "watch: {} is to be dressed, asked by {who}: a look of kind {kind}, id {:#010x} filed {:#010x}, mode {}; time {times} this way",
            lead.name,
            mem::u32(regs.rdx as usize).unwrap_or(0),
            mem::u32(regs.rdx as usize + 4).unwrap_or(0),
            regs.r8 as u8
        ));
    }
}

/// RESEARCH (test 6, 2026-12-07; only writes to the log): the composer's "add a piece"
/// (`rcx` -> {component, variant}, `edx` the state's handle). Seen the same day: the in-game
/// wardrobe is script code, which dresses a ped through the script command `game+0x3e829c0`;
/// two more script commands next to it (`0x3e82810`, `0x3e82870`) add pieces through
/// `0x3eb9560` and `0x3eb94c0`. Every piece a script adds is written down (800 at most, anew
/// each session); the other callers (the game's own outfits for everybody) are only counted.
const ADD_PIECE: usize = 0x01d8_e120;
const ADD_PIECE_PROLOGUE: [u8; 16] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x28];
/// Test 17: the state the game is putting together for a lead whose outfit the mod has just
/// set to the look picked in F5 (`states_merged`): the handle in the low half, the lead's index
/// plus one above it; 0 for none. While a piece is added to that state that the worn look
/// does not hold (the game's own cover for a bare chest, a piece linked to another), the add
/// is given `NEUTRAL` in its place: a piece the look does hold, which changes nothing.
static KEPT_STATE: AtomicU64 = AtomicU64::new(0);
static NEUTRAL: [std::sync::atomic::AtomicU32; 2] = [std::sync::atomic::AtomicU32::new(0), std::sync::atomic::AtomicU32::new(0)];
static KEPT_OUT_SAID: AtomicU64 = AtomicU64::new(0);
/// Lines written this session, and how often each caller added a piece.
static ADDED: Mutex<(u32, Vec<(u64, u32)>)> = Mutex::new((0, Vec::new()));
/// Component hashes added directly by game scripts this session (sorted), never stripped as foreign NPC pieces.
static SCRIPT_PIECES: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// How many times this session the surroundings of the marker piece's source were written.
static FOLLOWED: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn piece_added(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    let from = regs.ret.wrapping_sub(BASE.load(Relaxed) as u64);
    let piece = (mem::u32(regs.rcx as usize).unwrap_or(0), mem::u32(regs.rcx as usize + 4).unwrap_or(0));
    // Test 17: a piece for the guarded state that the worn look does not hold is kept out.
    let guarded = KEPT_STATE.load(Relaxed);
    if guarded != 0 && regs.rdx as u32 == guarded as u32 && NEUTRAL[0].load(Relaxed) != 0 {
        let lead = &LEADS[((guarded >> 32) as usize).saturating_sub(1).min(LEADS.len() - 1)];
        let held = lead.wearing_pieces.lock().map(|worn| worn.contains(&piece)).unwrap_or(true);
        if !held {
            if KEPT_OUT_SAID.fetch_add(1, Relaxed) < 60 {
                say(format_args!(
                    "{} wears: the game adds {:08x}:{:08x} by itself to the outfit it is putting together (state {:#x}, from game+{from:#x}); the look picked in F5 does not hold it and the wardrobe is OFF: kept out",
                    lead.name, piece.0, piece.1, regs.rdx as u32
                ));
            }
            regs.rcx = NEUTRAL.as_ptr() as u64;
            return;
        }
    }
    let script = (0x03e8_0000..0x03ec_0000).contains(&from);
    if script && piece.0 != 0 {
        if let Ok(mut sp) = SCRIPT_PIECES.lock() {
            if let Err(pos) = sp.binary_search(&piece.0) {
                if sp.len() < 256 {
                    sp.insert(pos, piece.0);
                }
            }
        }
    }
    let Ok(mut added) = ADDED.lock() else {
        return;
    };
    let times = match added.1.iter_mut().find(|(f, _)| *f == from) {
        Some(entry) => {
            entry.1 = entry.1.saturating_add(1);
            entry.1
        }
        None => {
            if added.1.len() >= 128 {
                return;
            }
            added.1.push((from, 1));
            1
        }
    };
    if script && added.0 < 800 {
        added.0 += 1;
        drop(added);
        say(format_args!(
            "watch: a script adds the piece {:08x}:{:08x} to state {:#x} (through game+{from:#x}; r8 {}, r9 {}; read from {:#x})",
            piece.0, piece.1, regs.rdx as u32, regs.r8 as u8, regs.r9 as u8, regs.rcx
        ));
        // Test 10: where the script read the piece from. For the first piece of the outfit saved
        // as Vicki in look 14 (5981b546), the words around that address are written: if the
        // script hands over its own record, this is the saved list or one step from it. Three
        // times a session at most; a row that cannot be read is left out.
        if piece.0 == 0x5981_b546 && FOLLOWED.fetch_add(1, Relaxed) < 3 {
            let place = regs.rcx as usize;
            say(format_args!("research: the script's 5981b546 was read from {place:#x}; the words around, from -0x200 to +0x400:"));
            for row in 0..0x18 {
                let at = place.wrapping_sub(0x200) + row * 0x40;
                let mut bytes = [0u8; 0x40];
                if mem::bytes(at, &mut bytes) {
                    let mut text = String::new();
                    for w in bytes.chunks_exact(4) {
                        let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
                        if v == 0 {
                            text.push_str(" .");
                        } else {
                            text.push_str(&format!(" {v:x}"));
                        }
                    }
                    say(format_args!("research:   {:+#06x}:{text}", at as i64 - place as i64));
                }
            }
        }
    } else if matches!(times, 1 | 100 | 10_000) {
        drop(added);
        let who = if from < 0x1000_0000 { format!("game+{from:#x}") } else { format!("outside game ({:#x})", regs.ret) };
        say(format_args!(
            "watch: pieces are added by {who}: {times} so far (this one {:08x}:{:08x} to state {:#x})",
            piece.0, piece.1, regs.rdx as u32
        ));
    }
}

/// TEST 12 (2026-12-07 night): the game's "finish a state" (`game+0x2773c10`: `ecx` the state's
/// handle, `rdx` a list of 32-bit ids, `r8` a list of 12-byte records, both with the count at
/// `+4` and the pointer at `+8`). Read from the code the same evening: a script makes a state,
/// adds its few items, FINISHES it (this routine adds the base pieces and composes; after it
/// the state cannot be changed: `CLEAR_STATE` only empties a state whose `+0x7c` is still 0),
/// then dresses the ped from it (`game+0x27782f0`). The 12-byte records are taken to be looks
/// (id, filed, kind): the base the items are laid over.
///
/// Written down, 300 times a session at most: the handle, the ids, the looks, the items the
/// state holds so far, its three marks.
///
/// And the fix tried here: for a lead who plays as a character with the wardrobe OFF, a state
/// whose base is the look that lead wears (the very look picked in F5, or one with the same
/// pieces) has the script's items taken out before it is finished. The game then composes
/// and puts on its own state, which is the look picked in F5: nothing is refused and nothing
/// answered falsely. `Lead::worn` leaves such an outfit alone (same pieces as the worn look).
const FINISH_STATE: usize = 0x0277_3c10;
const FINISH_STATE_PROLOGUE: [u8; 19] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0xA8, 0x00, 0x00, 0x00];
const FROM_STATE: usize = 0x0277_82f0;
const FROM_STATE_PROLOGUE: [u8; 13] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x80, 0x00, 0x00, 0x00];
static FINISHES_SAID: AtomicU64 = AtomicU64::new(0);
static FROM_STATE_SAID: AtomicU64 = AtomicU64::new(0);
static WHEEL_SAID: AtomicU64 = AtomicU64::new(0);
const WHEEL_CALLER_RVA: u64 = 0x04c3_8fda;

/// The items a state holds now: the pairs behind `+0x50` of its entry, `+0x4c` of them.
fn state_items(entry: usize) -> Pieces {
    let (Some(count), Some(pairs)) = (mem::u32(entry + 0x4c).filter(|n| *n <= 255), mem::u64(entry + 0x50)) else {
        return Vec::new();
    };
    (0..count as usize).filter_map(|i| Some((mem::u32(pairs as usize + i * 8)?, mem::u32(pairs as usize + i * 8 + 4)?))).collect()
}

unsafe extern "C" fn state_finished(regs: *mut Regs) {
    let regs = unsafe { &*regs };
    let handle = regs.rcx as u32;
    let c = composer();
    // SAFETY: the game's own getter for a state's entry, under the game's lock for its composer.
    let entry = unsafe {
        (c.lock)(c.the_lock);
        let entry = (c.entry_of)(handle) as usize;
        (c.unlock)(c.the_lock);
        entry
    };
    if entry < 0x1_0000 {
        return;
    }
    let items = state_items(entry);
    let list = |at: u64| (mem::u32(at as usize + 4).unwrap_or(0).min(8) as usize, mem::u64(at as usize + 8).unwrap_or(0) as usize);
    let (ids, ids_at) = list(regs.rdx);
    let (looks, looks_at) = list(regs.r8);
    let ret_rva = regs.ret.wrapping_sub(BASE.load(Relaxed) as u64);
    let wheel = ret_rva == WHEEL_CALLER_RVA;
    let said = if wheel { WHEEL_SAID.fetch_add(1, Relaxed) < 4 } else { FINISHES_SAID.fetch_add(1, Relaxed) < 300 };
    if said {
        let ids_text: Vec<String> = (0..ids).map(|i| format!("{:#x}", mem::u32(ids_at + i * 4).unwrap_or(0))).collect();
        let looks_text: Vec<String> = (0..looks)
            .map(|i| format!("{:08x}/{:08x}/{:08x}", mem::u32(looks_at + i * 12).unwrap_or(0), mem::u32(looks_at + i * 12 + 4).unwrap_or(0), mem::u32(looks_at + i * 12 + 8).unwrap_or(0)))
            .collect();
        say(format_args!(
            "finish: state {handle:#x} is finished (asked from game+{ret_rva:#x}; r9 {:#x}): ids [{}], looks [{}], marks {:?}/{:?}/{:?}, {} items so far: {}",
            regs.r9 as u32,
            ids_text.join(", "),
            looks_text.join(", "),
            mem::u8(entry + 0x7b),
            mem::u8(entry + 0x7c),
            mem::u8(entry + 0x7d),
            items.len(),
            shown(&items)
        ));
    }
    // Test 18: with look 14 loaded, the reported save's script dresses the lead through this
    // routine as well as through the merge (the ids are states: seen [0x150046, 0x70047]), and
    // Lucia's tank top came in here. The listed states get the same treatment as there.
    let listed: Vec<u32> = (0..ids).filter_map(|i| mem::u32(ids_at + i * 4)).collect();
    fit_states(handle, regs.ret, &listed, "finish");
}

/// TEST 13 (2026-12-07 night). Test 12 showed the fight in the reported save does not go
/// through "finish a state" at all: every 0.4 s a script makes an item state holding ONE piece
/// (Lucia's pendant, c3a087dc:69b66474), has `game+0x27a4e60` put a new state together from
/// a list of states (`rdx`: the count at `+4`, the handles behind `+8`), and dresses Lucia
/// from the new one. Read from the code: `0x27a50f0` empties the new state and copies every
/// listed state's pieces into it, the first one as it is (the base: what the ped has on), the
/// others as items laid over it.
///
/// Here, before the game does so: if the base state holds exactly the pieces of the look a
/// lead wears as a character with the wardrobe OFF, the other listed states are emptied
/// (`CLEAR_STATE`, which the game allows on a state not yet composed). The new state then
/// comes out as the look picked in F5, and the game puts on its own state. Written down, 300
/// times a session at most.
const MERGE_STATES: usize = 0x027a_4e60;
static MERGES_SAID: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" fn states_merged(regs: *mut Regs) {
    let regs = unsafe { &*regs };
    let count = mem::u32(regs.rdx as usize + 4).unwrap_or(0).min(8) as usize;
    let at = mem::u64(regs.rdx as usize + 8).unwrap_or(0) as usize;
    let ids: Vec<u32> = (0..count).filter_map(|i| mem::u32(at + i * 4)).collect();
    fit_states(regs.rcx as u32, regs.ret, &ids, "merge");
}

/// TEST 20 (2026-12-08): the root of the fight, as the watch of test 19 showed it on the
/// reported save. A script keeps a lead's outfit in order by asking the game what the PED wears
/// (`0x1ad8e10`, "fill a state from a ped": the body's pieces, the clothes, or both), adding
/// what it wants on top (there: Lucia's pendant), dressing the lead, and asking again. The mod
/// draws the character's look in place of what the game put on, so the answer never held the
/// pendant and the script went round without end, 2.5 times a second.
///
/// The fix tried here: the game is told what it put on. For a lead who wears a character with
/// the wardrobe OFF, the outfit the game last dressed them in is kept (`GAME_VIEW`: the body's
/// pieces and the clothes), and when the game fills a state from that lead's ped, the state is
/// given that outfit in place of the drawn one. The game's own states are no longer touched.
const TEST_20: bool = false;
/// Per lead: what the game last dressed them in, as (the body's pieces, the clothes).
static GAME_VIEW: Mutex<[Option<(Pieces, Pieces)>; 2]> = Mutex::new([None, None]);
/// The base (body) pieces a state was put together from, by the new state's handle.
static COMPOSED_FROM: Mutex<Vec<(u32, Pieces)>> = Mutex::new(Vec::new());
/// Per lead: the body's pieces of the state the game is about to dress them from.
static PENDING_BODY: Mutex<[Option<Pieces>; 2]> = Mutex::new([None, None]);
/// A fill of a state from a ped that has begun: (OS thread, ped, state, mode).
static FILLS: Mutex<Vec<(u32, u64, u32, u8)>> = Mutex::new(Vec::new());
static VIEW_SAID: AtomicU64 = AtomicU64::new(0);
/// The fill routine's way out: its pops before the `ret` (the result is in `al` by then).
const FILL_EXIT: usize = 0x01ad_9133;
const FILL_EXIT_BYTES: [u8; 6] = [0x5B, 0x5D, 0x5F, 0x5E, 0x41, 0x5C];

/// The pieces of the state `handle` as it stands (none when it names no state).
fn items_of_state(handle: u32) -> Pieces {
    let c = composer();
    // SAFETY: the game's own getter for a state's entry, under the game's lock for its composer.
    let entry = unsafe {
        (c.lock)(c.the_lock);
        let entry = (c.entry_of)(handle) as usize;
        (c.unlock)(c.the_lock);
        entry
    };
    if entry < 0x1_0000 { Vec::new() } else { state_items(entry) }
}

/// The game is about to dress `lead` from the state `handle`: which of its pieces are the
/// body's is kept for the dress that follows.
fn game_view_pending(lead: &Lead, handle: u32) {
    let base = COMPOSED_FROM.lock().ok().and_then(|mut from| from.iter().position(|f| f.0 == handle).map(|i| from.remove(i).1));
    if let Ok(mut pending) = PENDING_BODY.lock() {
        pending[lead.index] = base;
    }
}

/// The game dresses `lead` in the look at `appearance`: that is the game's view of what they
/// wear from now on. A look that was not put together from pieces, or of which it is not known
/// which pieces are the body's, leaves no view (the game is then told what is drawn, as before).
fn game_view_at_dress(lead: &Lead, appearance: u64) {
    // The mod's own dressing of the lead (a look picked in the menu) is not the game's doing.
    if IN_TICK.load(Relaxed) || appearance == lead.look.load(Relaxed) as u64 || lead.is_rebased_look(appearance) {
        return;
    }
    let composed = mem::u8(appearance as usize + 8).is_some_and(|k| k & 0xf == 3);
    let pieces = if composed { look_pieces(appearance) } else { None };
    let pending = PENDING_BODY.lock().ok().and_then(|mut p| p[lead.index].take());
    let Ok(mut view) = GAME_VIEW.lock() else { return };
    let body = pending.or_else(|| view[lead.index].as_ref().map(|v| v.0.clone()));
    view[lead.index] = match (pieces, body) {
        (Some(pieces), Some(body)) => {
            let flagged: Pieces = pieces.iter().filter(|p| body.contains(p)).copied().collect();
            let clothes: Pieces = pieces.iter().filter(|p| !body.contains(p)).copied().collect();
            if VIEW_SAID.fetch_add(1, Relaxed) < 60 {
                say(format_args!("{}: what the game has put on them is kept: {} body pieces, clothes: {}", lead.name, flagged.len(), shown(&clothes)));
            }
            Some((flagged, clothes))
        }
        _ => None,
    };
}

/// From the watch's hook at the entry of "fill a state from a ped": kept for the way out.
pub fn fill_entered(ped: u64, state: u32, mode: u8) {
    // SAFETY: no arguments.
    let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    if let Ok(mut fills) = FILLS.lock() {
        fills.retain(|f| f.0 != me);
        if fills.len() < 32 {
            fills.push((me, ped, state, mode));
        }
    }
}

/// At the way out of "fill a state from a ped": for a lead who wears a character with the
/// wardrobe OFF, the state is given what the game last put on the lead, in place of what the
/// mod draws (mode 0: the body's pieces, 1: the clothes, 2: both).
unsafe extern "C" fn fill_left(regs: *mut Regs) {
    let regs = unsafe { &*regs };
    // SAFETY: no arguments.
    let me = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    let Some((_, ped, state, mode)) = FILLS.lock().ok().and_then(|mut fills| fills.iter().position(|f| f.0 == me).map(|i| fills.swap_remove(i))) else {
        return;
    };
    if !TEST_20 || regs.rax & 0xff == 0 || ped < 0x1_0000 || settings::restore() {
        return;
    }
    let Some(lead) = mem::u64(ped as usize + 0x20).and_then(lead_of_record) else { return };
    if !lead.known() || !lead.wearing_ready() || settings::wardrobe(lead.index) != Wardrobe::Off {
        return;
    }
    let Some((body, clothes)) = GAME_VIEW.lock().ok().and_then(|v| v[lead.index].clone()) else { return };
    let want: Pieces = match mode {
        0 => body,
        1 => clothes,
        _ => body.into_iter().chain(clothes).collect(),
    };
    let drawn = items_of_state(state);
    if drawn.len() == want.len() && drawn.iter().all(|p| want.contains(p)) {
        return;
    }
    let c = composer();
    // SAFETY: the game's own routines to empty a state and to add a piece to it; the state is
    // one the game has just emptied and filled itself, so it is open for both.
    unsafe {
        (c.clear)(state);
        for piece in &want {
            let pair = [piece.0, piece.1];
            (c.add)(pair.as_ptr(), state, 0, 0);
        }
    }
    let n = VIEW_SAID.fetch_add(1, Relaxed);
    if n < 60 || n % 1000 == 0 {
        let now = items_of_state(state);
        say(format_args!(
            "{}: the game asks what they wear (mode {mode}, state {state:#x}): told what the game put on them, {} pieces, in place of the {} drawn; not drawn: [{}]; drawn and not told: [{}]",
            lead.name,
            now.len(),
            drawn.len(),
            shown(&now.iter().filter(|p| !drawn.contains(p)).copied().collect::<Pieces>()),
            shown(&drawn.iter().filter(|p| !now.contains(p)).copied().collect::<Pieces>())
        ));
    }
}

/// The states the game is about to put the state `new` together from (`ids`: the first is the
/// base, the others are laid over it), made to give the look a lead wears with the wardrobe
/// OFF; see `states_merged`. `what` names the routine in the log, `ret` its caller.
fn fit_states(new: u32, ret: u64, ids: &[u32], what: &str) {
    if ids.is_empty() {
        return;
    }
    let c = composer();
    let items_of = |id: u32| -> Pieces {
        // SAFETY: the game's own getter for a state's entry, under the game's lock for its composer.
        let entry = unsafe {
            (c.lock)(c.the_lock);
            let entry = (c.entry_of)(id) as usize;
            (c.unlock)(c.the_lock);
            entry
        };
        if entry < 0x1_0000 { Vec::new() } else { state_items(entry) }
    };
    let base = items_of(ids[0]);
    let ret_rva = ret.wrapping_sub(BASE.load(Relaxed) as u64);
    let wheel = ret_rva == WHEEL_CALLER_RVA;
    let said = if wheel {
        if what == "finish" {
            WHEEL_SAID.load(Relaxed) <= 4
        } else {
            WHEEL_SAID.fetch_add(1, Relaxed) < 4
        }
    } else {
        MERGES_SAID.fetch_add(1, Relaxed) < 300
    };
    if said {
        let others: Vec<String> = ids[1..].iter().map(|id| format!("{id:#x} [{}]", shown(&items_of(*id)))).collect();
        say(format_args!(
            "{what}: state {new:#x} is put together (asked from game+{ret_rva:#x}) from the base {:#x} ({} pieces) and {} more: {}",
            ids[0],
            base.len(),
            ids.len() - 1,
            others.join(", ")
        ));
    }
    if settings::restore() || base.is_empty() {
        return;
    }
    // TEST 20: which pieces of the state being put together are the body's (the base's).
    if let Ok(mut from) = COMPOSED_FROM.lock() {
        from.retain(|f| f.0 != new);
        if from.len() >= 16 {
            from.remove(0);
        }
        from.push((new, base.clone()));
    }
    if TEST_20 {
        // The states are left as the game has them (tests 12 to 18 rewrote them here).
        return;
    }
    // Where the worn look's pieces go that the base lacks: the first state laid over it, or
    // the base itself when it is the only one.
    let over = *ids.get(1).unwrap_or(&ids[0]);
    // Test 14: test 13 never acted. The base in the reported save is one fixed state of 28
    // pieces (the body: all of them pieces of the worn look), and the other state holds the
    // clothes she has on plus what the script added (Lucia's pendant where Vicki's was). So:
    // when every piece of the base is a piece of the look a lead wears with the wardrobe OFF,
    // the other states are emptied and the first of them is given the worn look's remaining
    // pieces. Base and items together are then the look picked in F5, piece for piece.
    for lead in &LEADS {
        if !lead.known() || !lead.wearing_ready() {
            continue;
        }
        if settings::wardrobe(lead.index) != Wardrobe::Off && !lead.body_theirs() {
            if ids.len() < 2 {
                continue;
            }
            let Some(profile) = lead.char_profile.lock().ok().map(|p| p.clone()) else {
                continue;
            };
            let own_body = lead.own_core.lock().ok().map(|o| o.clone()).unwrap_or_default();
            if verify_registry_base(&base, lead.index, &profile, &own_body).is_none() {
                continue;
            }
            for &id in &ids[1..] {
                let overlay = items_of_state(id);
                if let Some(cleaned) = strip_foreign_overlay_pieces(lead.index, &overlay, &profile, &own_body) {
                    // SAFETY: the game's own routines to empty a state and to add a piece to it;
                    // each takes the composer's lock itself. A composed/sealed state ignores
                    // `c.clear`, so we only re-add when `items_of_state(id)` is confirmed empty.
                    unsafe {
                        (c.clear)(id);
                    }
                    if items_of_state(id).is_empty() {
                        unsafe {
                            for &(comp, var) in &cleaned {
                                let pair = [comp, var];
                                (c.add)(pair.as_ptr(), id, 0, 0);
                            }
                        }
                        if said {
                            let after = items_of_state(id);
                            say(format_args!(
                                "{} wears: stripped foreign body pieces from overlay {id:#x} before {what} of state {new:#x} ({} -> want {} -> got {} pieces)",
                                lead.name,
                                overlay.len(),
                                cleaned.len(),
                                after.len()
                            ));
                        }
                    }
                }
            }
            break;
        }
        let worn: Pieces = lead.wearing_pieces.lock().map(|p| p.clone()).unwrap_or_default();
        // Test 15: test 14 held for the look the save was loaded in and no other: the base is
        // the body AND hair of that look (after look 1 was picked it still held look 0's bun
        // 49ac91c5 and 4ddc4266, which look 1 has not), so it was no longer part of the worn
        // look. Now: a base of which two thirds or more are pieces of the worn look is this
        // lead's. If it is not part of the worn look, the base state itself is emptied and
        // given the whole worn look (the game lets a state that is not composed be changed);
        // the other states are emptied; the first of them gets what the base then still lacks.
        let held = base.iter().filter(|p| worn.contains(p)).count();
        if worn.is_empty() || held * 3 < base.len() * 2 {
            continue;
        }
        let before: Vec<usize> = ids[1..].iter().map(|id| items_of(*id).len()).collect();
        let stale = held != base.len();
        // Test 17: from here until the next such state, pieces the game adds to the new state
        // by itself are kept to those of the worn look (`piece_added`).
        NEUTRAL[0].store(worn[0].0, Relaxed);
        NEUTRAL[1].store(worn[0].1, Relaxed);
        KEPT_STATE.store(u64::from(new) | ((lead.index as u64 + 1) << 32), Relaxed);
        // SAFETY: the game's own routines to empty a state and to add a piece to it, as the
        // base skin uses them; each takes the composer's lock itself. A state already composed
        // is left as it is by both (seen in the counts written below).
        let base_now = unsafe {
            if stale {
                (c.clear)(ids[0]);
                for piece in &worn {
                    let pair = [piece.0, piece.1];
                    (c.add)(pair.as_ptr(), ids[0], 0, 0);
                }
            }
            for id in &ids[1..] {
                (c.clear)(*id);
            }
            let base_now = items_of(ids[0]);
            for piece in worn.iter().filter(|p| !base_now.contains(p)) {
                let pair = [piece.0, piece.1];
                (c.add)(pair.as_ptr(), over, 0, 0);
            }
            base_now
        };
        if said {
            let after = items_of(over);
            let odd: Pieces = base_now.iter().filter(|p| !worn.contains(p)).copied().collect();
            say(format_args!(
                "{} wears: the wardrobe is OFF and this is their body ({held} of the base's {} pieces are the worn look's){}: the base {:#x} now holds {} pieces ({} of them not the worn look's: {}); state {:#x} held {:?} items and now holds {}: {}",
                lead.name,
                base.len(),
                if stale { "; the base was of another look and is given the worn one" } else { "" },
                ids[0],
                base_now.len(),
                odd.len(),
                shown(&odd),
                over,
                before,
                after.len(),
                shown(&after)
            ));
        }
        break;
    }
}

/// TEST 12: the game dresses a ped from a state (`rcx` the ped, `edx` the state's handle): which
/// state goes onto which lead, written down (200 times a session at most).
unsafe extern "C" fn state_put_on(regs: *mut Regs) {
    let regs = unsafe { &*regs };
    if regs.rcx < 0x1_0000 {
        return;
    }
    let Some(lead) = mem::u64(regs.rcx as usize + 0x20).and_then(lead_of_record) else {
        return;
    };
    game_view_pending(lead, regs.rdx as u32);
    if FROM_STATE_SAID.load(Relaxed) >= 200 {
        return;
    }
    FROM_STATE_SAID.fetch_add(1, Relaxed);
    say(format_args!(
        "finish: state {:#x} is put on {}'s ped {:#x} (asked from game+{:#x})",
        regs.rdx as u32,
        lead.name,
        regs.rcx,
        regs.ret.wrapping_sub(BASE.load(Relaxed) as u64)
    ));
}

/// Before the dress call in the game's wrapper: a repeat of the last replaced request for the
/// same ped within a second is answered "done" (`rax` = 1) and left out.
unsafe extern "C" fn dress_called(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    regs.rax = 0;
    if regs.rcx < 0x1_0000 {
        return;
    }
    let Some(lead) = mem::u64(regs.rcx as usize + 0x20).and_then(lead_of_record) else {
        return;
    };
    watch(lead, regs);
    if lead.worn_peek(regs.rdx).is_none() {
        return;
    }
    let mut look = [0u8; 12];
    if !mem::bytes(regs.rdx as usize, &mut look) {
        return;
    }
    let asked = (regs.rcx, look, regs.r8 as u8, regs.r9 as u32);
    let now = std::time::Instant::now();
    let Ok(mut last) = WEARS_LAST.lock() else {
        return;
    };
    // Never an outfit the game put together itself (kind 3: the wardrobe's, a shop's, a
    // save's). The filter was made for a look of kind 1 asked for 14 times a second without
    // end (after a grenade, 2026-12-02). Answered "done" without the call, the game waits for
    // an outfit that never comes: on 2026-12-05 one such answer in the wardrobe (as Mandy,
    // 22:36:22) was followed by a load that never finished, and the same answer given on
    // purpose in 0.5.6 left the quick menu dead.
    let composed = look[8] & 0xf == 3;
    // Test 2 (2026-12-07): the one case in which an outfit of kind 3 is answered "done" after
    // all. The game has asked for this very outfit `INSIST_TIMES` times in a row and was given
    // the look picked in F5 each time (`Lead::insisted`): the lead wears that look already, and
    // dressing them in it once more is only the flicker. The game goes on asking; nothing is
    // dressed. Six in a row is twice the most our own games have asked (3), so the wardrobe's
    // and the menus' requests, where a "done" without the call did harm, stay as they are.
    //
    // WITHDRAWN the same evening (`INSIST_DONE` false). It held the look and ended the asking,
    // here and in the reporter's game; but with it he could load no save but the autosave, on
    // two builds of the runtime: a loading screen without end. The load waits for the outfit it
    // asked for, as on 2026-12-05. The count and the log line stay; the request is dressed.
    if composed {
        let times = lead.insisted(regs.rdx);
        if times >= INSIST_TIMES && !INSIST_DONE {
            if times == INSIST_TIMES {
                say(format_args!(
                    "{} wears: the game asked {times} times in a row for an outfit of its own (filed {:#010x}) and was given the outfit picked in F5 each time (only noted: it is dressed again each time); {}",
                    lead.name,
                    u32::from_le_bytes([look[4], look[5], look[6], look[7]]),
                    lead.against_worn(regs.rdx)
                ));
            }
        } else if times >= INSIST_TIMES {
            regs.rax = 1;
            if times == INSIST_TIMES {
                say(format_args!(
                    "{} wears: the game asked {times} times in a row for an outfit of its own (filed {:#010x}) and was given the outfit picked in F5 each time: from now on this request is answered \"done\" and nobody is dressed again; {}",
                    lead.name,
                    u32::from_le_bytes([look[4], look[5], look[6], look[7]]),
                    lead.against_worn(regs.rdx)
                ));
            } else if times % 200 == 0 {
                say(format_args!("{} wears: the game still asks for that outfit (filed {:#010x}): {times} times in a row so far, answered \"done\"", lead.name, u32::from_le_bytes([look[4], look[5], look[6], look[7]])));
            }
            return;
        }
    }
    if let Some((before, when)) = last.as_ref() {
        if !composed && *before == asked && now.duration_since(*when) < WEARS_RUN {
            regs.rax = 1;
            let n = WEARS_SKIPPED.fetch_add(1, Relaxed) + 1;
            if n == 1 || n % 1000 == 0 {
                say(format_args!("{} wears: a repeat of the last request for the same ped was left out ({n} so far)", lead.name));
            }
        }
    }
    *last = Some((asked, now));
}

/// TEST 22 (2026-12-08), "body: theirs" with the lead's own identity and a choice of moves.
/// A lead built from a character's own model had no voice or subtitles, no punches or kicks
/// and an odd health bar (the user, 2026-12-07). A lead tried here, from notes the user was
/// given by someone building on this mod (not yet seen in a run of ours): the game reads two
/// words of a model's record only while it builds a ped of it, `+0x174` (who this is: the hash
/// of `player_lucia` / `player_jason` for a lead; it is also the key the game files a lead's
/// outfits under) and `+0x25c` (the brawling style). So, just before the game builds the lead
/// from the character's model, the lead's own identity and the moves chosen (the lead's own,
/// the other lead's, or the character's) are written into the character's record, and the
/// character's own two words are put back a few seconds later (`body_give_back`, from the
/// mod's own thread), so the game's own peds of that character stay as they were.
const RECORD_IDENTITY: usize = 0x174;
const RECORD_BRAWL: usize = 0x25c;
/// The identity each lead's own record must hold: checked before anything is written.
const LEAD_IDENTITY: [u32; 2] = [0xd058_819f, 0x072b_3ff4];
/// Test 24: was 3 s. The user saw (2026-12-09) the lead switched TO after a load come up with a red
/// health bar and no voice, while the lead played at the load was right: the game reads the record
/// again when a lead becomes the player, long after 3 s. So the words stay lent while the lead is
/// built from that model; they go back when the lead is built otherwise (`build_entered`).
const LENT_FOR: std::time::Duration = std::time::Duration::from_secs(60 * 60 * 24 * 365);

/// A character's record with a lead's words in it: the record, the character's own two words
/// (to be put back), and when they were replaced.
struct Lent {
    record: usize,
    identity: u32,
    brawl: u32,
    /// Test 25: the further words lent (`lend_extra` in the ini): each offset with the
    /// character's own word, to be put back.
    extra: Vec<(usize, u32)>,
    when: std::time::Instant,
}

/// Puts back everything `l` lent.
fn give_back_words(l: &Lent) -> bool {
    let mut done = mem::write_u32(l.record + RECORD_IDENTITY, l.identity) && mem::write_u32(l.record + RECORD_BRAWL, l.brawl);
    for (off, v) in &l.extra {
        done &= mem::write_u32(l.record + off, *v);
    }
    done
}

/// Per lead: what that lead has lent to a character's record and not yet taken back.
static LENT: Mutex<[Option<Lent>; 2]> = Mutex::new([None, None]);

/// The lead is about to be built from the character's own model: see above.
fn body_lend(lead: &Lead) {
    let (own, other) = (lead.record.load(Relaxed), lead.other_record.load(Relaxed));
    if own < 0x1_0000 || other < 0x1_0000 || own == other {
        return;
    }
    let Ok(mut lent) = LENT.lock() else { return };
    // What this lead lent before goes back first (a load right after a load).
    if let Some(l) = lent[lead.index].take() {
        give_back_words(&l);
    }
    let (Some(own_identity), Some(own_brawl)) = (mem::u32(own + RECORD_IDENTITY), mem::u32(own + RECORD_BRAWL)) else { return };
    // The character's own words: as the other lead kept them, if that lead has lent to the same
    // record and not taken back yet; else as they stand.
    let kept = lent[1 - lead.index].as_ref().filter(|l| l.record == other).map(|l| (l.identity, l.brawl));
    let Some((their_identity, their_brawl)) = kept.or_else(|| Some((mem::u32(other + RECORD_IDENTITY)?, mem::u32(other + RECORD_BRAWL)?))) else { return };
    if own_identity != LEAD_IDENTITY[lead.index] {
        say(format_args!(
            "{}: body: theirs: nothing lent: the lead's record holds {own_identity:08x} at +0x174, not {:08x} (another game build?)",
            lead.name,
            LEAD_IDENTITY[lead.index]
        ));
        return;
    }
    let (brawl, whose) = match settings::moves(lead.index) {
        1 => match Some(LEADS[1 - lead.index].record.load(Relaxed)).filter(|r| *r >= 0x1_0000).and_then(|r| mem::u32(r + RECORD_BRAWL)) {
            Some(b) => (b, "the other lead's"),
            None => (own_brawl, "the lead's own (the other lead's model is not known yet)"),
        },
        2 => (their_brawl, "the character's own"),
        _ => (own_brawl, "the lead's own"),
    };
    // RESEARCH (test 23): where the lead's record and the character's differ, before anything
    // is written: the words an ordinary character's model does not share with a lead's.
    let differ: Vec<String> = (0..0x2a0)
        .step_by(4)
        .filter_map(|off| {
            let (a, b) = (mem::u32(own + off)?, mem::u32(other + off)?);
            (a != b).then(|| format!("+{off:#x} {a:08x}/{b:08x}"))
        })
        .collect();
    let _ = differ;
    let done = mem::write_u32(other + RECORD_IDENTITY, own_identity) && mem::write_u32(other + RECORD_BRAWL, brawl);
    say(format_args!(
        "{}: body: theirs: the character's record gets the lead's identity {own_identity:08x} (was {their_identity:08x}) and the moves {brawl:08x}, {whose} (was {their_brawl:08x}; the lead's own {own_brawl:08x}): {}",
        lead.name,
        if done { "written, kept while the lead is built from that model" } else { "COULD NOT BE WRITTEN" }
    ));
    // TEST 25: the further words the ini names (`lend_extra`), from the lead's record too.
    let other_kept: Vec<(usize, u32)> = lent[1 - lead.index].as_ref().filter(|l| l.record == other).map(|l| l.extra.clone()).unwrap_or_default();
    let mut extra = Vec::new();
    let mut said = Vec::new();
    for off in settings::lend_extra() {
        if off == RECORD_IDENTITY || off == RECORD_BRAWL || off >= 0x2a0 || off % 4 != 0 {
            continue;
        }
        let Some(mine) = mem::u32(own + off) else { continue };
        let theirs = other_kept.iter().find(|e| e.0 == off).map(|e| e.1).or_else(|| mem::u32(other + off));
        let Some(theirs) = theirs else { continue };
        if mem::write_u32(other + off, mine) {
            extra.push((off, theirs));
            said.push(format!("+{off:#x} {theirs:08x}->{mine:08x}"));
        }
    }
    say(format_args!("{}: body: theirs: test 25: {} further words lent: {}", lead.name, said.len(), if said.is_empty() { "none (lend_extra is empty)".to_string() } else { said.join(" ") }));
    lent[lead.index] = Some(Lent { record: other, identity: their_identity, brawl: their_brawl, extra, when: std::time::Instant::now() });
}

/// Puts a character's own two words back into its record: for `lead` only, or for both;
/// with `only_due`, only what was lent `LENT_FOR` ago or longer. Touches memory and the log
/// only (it is called from the mod's own thread too, where no game routine may be run).
pub fn body_give_back(lead: Option<usize>, only_due: bool) {
    let Ok(mut lent) = LENT.lock() else { return };
    for (index, slot) in lent.iter_mut().enumerate() {
        if lead.is_some_and(|l| l != index) || !slot.as_ref().is_some_and(|l| !only_due || l.when.elapsed() >= LENT_FOR) {
            continue;
        }
        if let Some(l) = slot.take() {
            let done = give_back_words(&l);
            say(format_args!(
                "{}: body: theirs: the character's own identity {:08x}, moves {:08x} and {} further words are back in its record{}",
                LEADS[index].name,
                l.identity,
                l.brawl,
                l.extra.len(),
                if done { "" } else { " (COULD NOT BE WRITTEN)" }
            ));
        }
    }
}

/// Alpha 2.1: the Moves choice on a lead's OWN body too (Jason fighting like Lucia, and the other
/// way round, with the wardrobe still working). The lead's own record gets the chosen brawling
/// style just before the lead is built; the original is kept and written back when the choice
/// is the lead's own again or the lead is built from a character's model.
static OWN_MOVES: Mutex<[Option<u32>; 2]> = Mutex::new([None, None]);

fn own_moves(lead: &Lead, active: bool) {
    let own = lead.record.load(Relaxed);
    if own < 0x1_0000 {
        return;
    }
    let Ok(mut kept) = OWN_MOVES.lock() else { return };
    let original = |i: usize, kept: &[Option<u32>; 2]| -> Option<u32> {
        kept[i].or_else(|| Some(LEADS[i].record.load(Relaxed)).filter(|r| *r >= 0x1_0000).and_then(|r| mem::u32(r + RECORD_BRAWL)))
    };
    let Some(mine) = original(lead.index, &kept) else { return };
    let want = if !active {
        mine
    } else {
        match settings::moves(lead.index) {
            1 => original(1 - lead.index, &kept).unwrap_or(mine),
            2 => Some(lead.other_record.load(Relaxed)).filter(|r| *r >= 0x1_0000 && settings::character(lead.index).key != 0).and_then(|r| mem::u32(r + RECORD_BRAWL)).unwrap_or(mine),
            _ => mine,
        }
    };
    if want == mine {
        if kept[lead.index].take().is_some() {
            mem::write_u32(own + RECORD_BRAWL, mine);
            say(format_args!("{}: moves: their own again", lead.name));
        }
        return;
    }
    kept[lead.index] = Some(mine);
    if mem::write_u32(own + RECORD_BRAWL, want) {
        say(format_args!("{}: moves: {want:08x} on their own body (their own {mine:08x})", lead.name));
    }
}

/// Entry of the routine that builds a ped dressed: `ecx` the model number, `rdx` the appearance.
unsafe extern "C" fn build_entered(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    ready_early();
    let number = (regs.rcx as u32 & NO_MODEL) as usize;
    let Some(lead) = LEADS.iter().find(|l| l.known() && l.number.load(Relaxed) == number) else {
        // "Swap places": a ped of the character a lead plays as.
        if let Some(lead) = LEADS.iter().find(|l| l.played() && number != NO_MODEL as usize && l.other_number.load(Relaxed) == number) {
            swap_in(lead, regs, "built", 0);
        }
        return;
    };
    let wearing = lead.wearing_ready();
    if !(wearing && lead.body_theirs()) {
        // Built as themselves, or in a look on their own model: nothing of theirs stays lent.
        body_give_back(Some(lead.index), false);
    }
    own_moves(lead, !(wearing && lead.body_theirs()) && !settings::restore());
    if wearing && lead.body_theirs() {
        // "Body: theirs": the model's number is the character's, the look the one picked.
        let (other, look) = (lead.other_number.load(Relaxed) as u64, lead.look.load(Relaxed) as u64);
        lead.body_files();
        body_lend(lead);
        wears_said(lead, "body: theirs (experimental): built from the character's own model, in the look picked", regs.rdx, 0, regs.ret);
        regs.rcx = (regs.rcx & !u64::from(NO_MODEL)) | other;
        if look != 0 {
            regs.rdx = look;
        }
        return;
    }
    if let Some(look) = lead.worn(regs.rdx) {
        lead.files_this_session(look);
        let label = if !wearing {
            "built in their own default look"
        } else if look != lead.look.load(Relaxed) as u64 {
            "built in re-based game outfit"
        } else {
            "built in the other look"
        };
        wears_said(lead, label, regs.rdx, 0, regs.ret);
        regs.rdx = look;
    }
}

/// Entry of the make-the-player routine (a session starts): the looks' files are asked for anew.
unsafe extern "C" fn create_entered(_regs: *mut Regs) {
    if IN_TICK.load(Relaxed) {
        return;
    }
    // Research: the watch on add-a-piece writes its lines anew in each session.
    if let Ok(mut added) = ADDED.lock() {
        added.0 = 0;
    }
    if let Ok(mut sp) = SCRIPT_PIECES.lock() {
        sp.clear();
    }
    FOLLOWED.store(0, Relaxed);
    FINISHES_SAID.store(0, Relaxed);
    FROM_STATE_SAID.store(0, Relaxed);
    MERGES_SAID.store(0, Relaxed);
    WHEEL_SAID.store(0, Relaxed);
    KEPT_OUT_SAID.store(0, Relaxed);
    KEPT_STATE.store(0, Relaxed);
    // Test 20: what the game put on the leads went with the session before.
    if let Ok(mut view) = GAME_VIEW.lock() {
        *view = [None, None];
    }
    if let Ok(mut pending) = PENDING_BODY.lock() {
        *pending = [None, None];
    }
    if let Ok(mut from) = COMPOSED_FROM.lock() {
        from.clear();
    }
    VIEW_SAID.store(0, Relaxed);
    for lead in &LEADS {
        // Asked for at once, and again when the lead's ped is built (`files_this_session`):
        // the game puts the save's outfit together from what is loaded by then.
        if lead.wearing() {
            ask_files(lead.number.load(Relaxed) as u32, lead.files_look());
            say(format_args!("{} wears: a session starts: the look's files are asked for", lead.name));
        } else if settings::swapped(lead.index) && !settings::restore() && lead.known() && lead.own_look.load(Relaxed) != 0 {
            // A lead who is themselves again after playing as someone else: their own look's
            // files, asked for as early as a worn look's are, so that the game has them when it
            // puts the save's outfit together.
            ask_files(lead.number.load(Relaxed) as u32, lead.own_look.load(Relaxed));
            say(format_args!("{} is themselves again: a session starts: their own look's files are asked for", lead.name));
        }
        lead.loaded.store(false, Relaxed);
        // The base skin's look went with the session before: made again at the first request.
        lead.skin_made.store(false, Relaxed);
        lead.skin_stale.store(true, Relaxed);
        lead.strip_stale.store(true, Relaxed);
        if let Ok(mut rb) = lead.rebased.lock() {
            rb.stale = true;
            rb.invalidate();
        }
        if let Ok(mut pc) = lead.prev_core.lock() {
            pc.clear();
        }
        if let Ok(mut other) = lead.session_other_components.lock() {
            other.clear();
        }
        // "Swap places": the lead's own look for the character's model, asked for at once too.
        lead.stand_in_asked.store(false, Relaxed);
        lead.body_asked.store(false, Relaxed);
        if lead.body_theirs() {
            lead.body_files();
        }
        if lead.played() {
            lead.stand_in_files();
        }
    }
    if let Ok(mut last) = WEARS_LAST.lock() {
        *last = None;
    }
    if let Ok(mut seen) = PIECES_SEEN.lock() {
        seen.clear();
    }
    if let Ok(mut said) = GUARDED.lock() {
        said.clear();
    }
}

/// Before the game's every-frame removal of peds, on its own thread: acts on a change of a
/// lead's character or look, or of the mod on/off.
unsafe extern "C" fn tick(_regs: *mut Regs) {
    if TICKS.fetch_add(1, Relaxed) == 0 {
        say(format_args!("the every-frame hook runs"));
    }
    if IN_TICK.swap(true, Relaxed) {
        return;
    }
    for lead in &LEADS {
        // The base skin, made a moment ago and not taken in that frame: asked again, every
        // tenth frame, until it is taken or the count runs out.
        let left = lead.skin_retry.load(Relaxed);
        if left > 0 {
            lead.skin_retry.store(left - 1, Relaxed);
            if left % 10 == 0 && lead.skin_worn.load(Relaxed) && lead.dress_player(lead.look.load(Relaxed), "the base skin, again") {
                lead.skin_retry.store(0, Relaxed);
            }
        }
        let key = settings::character(lead.index).key;
        let wardrobe_off = settings::wardrobe(lead.index) == Wardrobe::Off;
        let now = (key, settings::look(lead.index), settings::restore() || key == 0, wardrobe_off, settings::strip_mask(lead.index));
        let before = {
            let Ok(mut seen) = lead.seen.lock() else { continue };
            seen.replace(now)
        };
        // What the run started with is no change.
        let Some(before) = before else { continue };
        if before == now {
            continue;
        }
        let who = settings::character(lead.index).name;
        if now.2 {
            if !before.2 {
                say(format_args!("{} is now as the game has them ({})", lead.name, if settings::restore() { "the mod is OFF" } else { "no character chosen" }));
                lead.take_off();
            }
        } else if before.0 != now.0 || before.1 != now.1 || before.2 {
            say(format_args!("{} now plays as {who}, look {}", lead.name, now.1));
            if lead.wearing() {
                lead.put_on();
            } else {
                // The character cannot be worn: not left in the one before.
                lead.take_off();
            }
        } else if now.3 && !before.3 {
            say(format_args!("{} wears: wardrobe turned OFF: putting on {who}, look {}", lead.name, now.1));
            if lead.wearing() {
                lead.put_on();
            }
        } else if !now.3 && before.3 {
            if let Ok(mut said) = GUARDED.lock() {
                said.clear();
            }
            if let Ok(mut all) = INSIST.lock() {
                all[lead.index].clear();
            }
            say(format_args!("{} wears: wardrobe turned ON for {who}", lead.name));
        } else if before.4 != now.4 {
            say(format_args!("{} wears: no-tattoo strip {} -> {}: putting on {who}, look {}", lead.name, before.4, now.4, now.1));
            if lead.wearing() {
                lead.put_on();
            }
        }
    }
    IN_TICK.store(false, Relaxed);
}

/// Every committed read-write stretch of the process, handed to `each` in pieces of at most
/// 1 MiB (the piece's address, its bytes). A stretch that holds one of `not` is left out (our
/// own buffers, which would otherwise be found holding what was just read).
fn each_piece(not: &[(usize, usize)], mut each: impl FnMut(usize, &[u8])) -> u64 {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery};
    let mut chunk = vec![0u8; 1 << 20];
    let ours = (chunk.as_ptr() as usize, chunk.as_ptr() as usize + chunk.len());
    let (mut at, mut read) = (0x1_0000usize, 0u64);
    while at < 0x7fff_ffff_0000 {
        // SAFETY: a query of our own address space.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const c_void, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, size) = (info.BaseAddress as usize, info.RegionSize);
        if size == 0 {
            break;
        }
        let skip = (base < ours.1 && base + size > ours.0) || not.iter().any(|(lo, hi)| base < *hi && base + size > *lo);
        if info.State == MEM_COMMIT && info.Protect == PAGE_READWRITE && !skip {
            let mut off = 0;
            while off < size {
                let n = (size - off).min(chunk.len());
                if mem::bytes(base + off, &mut chunk[..n]) {
                    read += n as u64;
                    each(base + off, &chunk[..n]);
                }
                off += n;
            }
        }
        at = base.saturating_add(size);
    }
    read
}

/// RESEARCH (test 23), on F6, from the mod's own thread (it takes up to a minute and runs no
/// game routine): where the two leads' moves values (the word at `+0x25c` of each lead's model
/// record) stand in the game's memory, each place with the words around it. One of the places
/// should be the game's own table of fighting styles; Jason's entry and Lucia's side by side
/// show what a style carries besides the moves (the user saw Jason's health bar come with
/// Jason's moves, 2026-12-08).
/// RESEARCH (test 27), on F6: what the model record's word at `+0x1c0` points to. Both leads hold
/// the same pointer there and every ordinary character another one (log of 2026-12-09), and
/// copying it is what cured the red health bar. Each distinct block is written out word by word
/// (as hex, and as a number where it reads as a plausible float), with whose record points at it.
pub fn research_stat_blocks() {
    let mut owners: Vec<(u64, Vec<String>)> = Vec::new();
    for lead in &LEADS {
        for (record, whose) in [(lead.record.load(Relaxed), lead.name.to_string()), (lead.other_record.load(Relaxed), format!("{}'s character", lead.name))] {
            if record < 0x1_0000 {
                continue;
            }
            // While Body: Theirs has lent the lead's pointer, the character's own is in LENT.
            let own = LENT.lock().ok().and_then(|l| l.iter().flatten().find(|x| x.record == record).and_then(|x| x.extra.iter().find(|e| e.0 == 0x1c0).map(|e| e.1)));
            let Some(now) = mem::u64(record + 0x1c0) else { continue };
            let p = match own {
                Some(lo) => (now & 0xffff_ffff_0000_0000) | u64::from(lo),
                None => now,
            };
            match owners.iter_mut().find(|o| o.0 == p) {
                Some(o) => o.1.push(whose),
                None => owners.push((p, vec![whose])),
            }
        }
    }
    say(format_args!("research: +0x1c0 blocks: {} different ones", owners.len()));
    for (p, whose) in &owners {
        say(format_args!("research: +0x1c0 block {p:#x}, used by {}", whose.join(", ")));
        if *p < 0x1_0000 {
            continue;
        }
        for row in 0..16usize {
            let at = *p as usize + row * 0x20;
            let w: Vec<String> = (0..8)
                .map(|i| match mem::u32(at + i * 4) {
                    Some(v) => {
                        let f = f32::from_bits(v);
                        if f.is_finite() && f.abs() >= 0.01 && f.abs() <= 100000.0 && v != 0 { format!("{v:08x}({f})") } else { format!("{v:08x}") }
                    }
                    None => "?".to_string(),
                })
                .collect();
            say(format_args!("research: +0x1c0 block {p:#x} +{:#05x}: {}", row * 0x20, w.join(" ")));
        }
    }
}

pub fn research_styles() {
    let started = std::time::Instant::now();
    let mut wanted: Vec<(u32, &str)> = Vec::new();
    let mut records: Vec<usize> = Vec::new();
    for lead in &LEADS {
        let record = lead.record.load(Relaxed);
        if record >= 0x1_0000 {
            records.push(record);
            if let Some(v) = mem::u32(record + RECORD_BRAWL).filter(|v| *v != 0 && !wanted.iter().any(|w| w.0 == *v)) {
                wanted.push((v, lead.name));
            }
        }
        let other = lead.other_record.load(Relaxed);
        if other >= 0x1_0000 {
            records.push(other);
        }
    }
    if wanted.is_empty() {
        say(format_args!("research: styles: the leads' records are not known yet (load a save first)"));
        return;
    }
    let mut hits: Vec<(usize, usize)> = Vec::new();
    let read = each_piece(&[], |address, bytes| {
        for (i, w) in bytes.chunks_exact(4).enumerate() {
            let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
            if let Some(which) = wanted.iter().position(|x| x.0 == v) {
                if hits.len() < 400 {
                    hits.push((which, address + i * 4));
                }
            }
        }
    });
    say(format_args!(
        "research: styles: {} places hold {} ({} MiB read in {:.1} s)",
        hits.len(),
        wanted.iter().map(|w| format!("{}'s moves {:08x}", w.1, w.0)).collect::<Vec<_>>().join(" or "),
        read >> 20,
        started.elapsed().as_secs_f32()
    ));
    let mut shown = [0usize; 2];
    for (which, place) in hits {
        let in_record = records.iter().any(|r| place == r + RECORD_BRAWL);
        if in_record {
            say(format_args!("research: styles: {}'s at {place:#x}: a model record's own word", wanted[which].1));
            continue;
        }
        if shown[which.min(1)] >= 14 {
            continue;
        }
        shown[which.min(1)] += 1;
        let words: Vec<String> = (0..72)
            .map(|i| match mem::u32(place.wrapping_sub(32) + i * 4) {
                Some(0) => ".".to_string(),
                Some(v) => format!("{v:08x}"),
                None => "?".to_string(),
            })
            .collect();
        say(format_args!("research: styles: {}'s at {place:#x}; the words from 32 bytes before it: {}", wanted[which].1, words.join(" ")));
    }
}

/// The words from `before` bytes before `place` to `after` bytes after it, a dot for a zero.
fn words_around(place: usize, before: usize, after: usize) -> String {
    let mut text = String::new();
    let mut at = place.wrapping_sub(before);
    while at < place + after {
        if at == place {
            text.push_str(" |");
        }
        match mem::u32(at) {
            Some(0) => text.push_str(" ."),
            Some(v) => text.push_str(&format!(" {v:x}")),
            None => text.push_str(" ?"),
        }
        at += 4;
    }
    text
}

/// RESEARCH (test 11, 2026-12-07; reads only, writes to the log): what points to the saved
/// outfit. Seen in test 8, right after a load and before any wardrobe was opened: the saved
/// outfits' pieces stand in the game's memory as small arrays of 8-byte pairs, one array after
/// another (Lucia's outfits and the one saved as Vicki). On F6: (1) every place where the
/// Vicki outfit's four middle pairs stand in a row; (2) every 8-byte word in memory that points
/// at such an array (or up to 0x10 before it); (3) what points at those words' surroundings,
/// and so on, four steps up. A holder inside the game's own image is named by its offset: that
/// is a fixed place the mod could start from.
#[allow(dead_code)]
pub fn research_chase() {
    const CORE: [u32; 8] = [0x5981_b546, 0x44e2_1c90, 0x222a_479c, 0x9dbb_fb97, 0x11a1_bdcf, 0x44e2_1c90, 0xb987_1841, 0x44e2_1c90];
    let started = std::time::Instant::now();
    let base = BASE.load(Relaxed);
    say(format_args!("research: F6: looking for the saved Vicki outfit's list and for what points to it (four passes over memory, some seconds each)"));
    let mut arrays: Vec<usize> = Vec::with_capacity(64);
    let read = each_piece(&[], |at, bytes| {
        let word = |k: usize| u32::from_le_bytes([bytes[k], bytes[k + 1], bytes[k + 2], bytes[k + 3]]);
        let mut i = 0;
        while i + 32 <= bytes.len() {
            if word(i) == CORE[0] && (1..8).all(|k| word(i + 4 * k) == CORE[k]) && arrays.len() < 64 {
                arrays.push(at + i);
            }
            i += 4;
        }
    });
    say(format_args!("research: the four pairs stand in a row at {} places ({} MiB read)", arrays.len(), read >> 20));
    // What is looked for in each pass: stretches of addresses, each with what it is.
    let mut wanted: Vec<(usize, usize, String)> = Vec::with_capacity(64);
    for place in &arrays {
        let first = if mem::u32(place.wrapping_sub(8)) == Some(0x5445_1fcd) { place - 8 } else { *place };
        say(format_args!("research:   list at {first:#x}:{}", words_around(first, 0x20, 0x50)));
        wanted.push((first.saturating_sub(0x10), first + 1, format!("the list at {first:#x}")));
    }
    for pass in 1..=4 {
        if wanted.is_empty() {
            break;
        }
        let (low, high) = (wanted.iter().map(|w| w.0).min().unwrap_or(0), wanted.iter().map(|w| w.1).max().unwrap_or(0));
        let mut holders: Vec<(usize, usize, usize)> = Vec::with_capacity(256);
        let not = [
            (wanted.as_ptr() as usize, wanted.as_ptr() as usize + wanted.capacity() * std::mem::size_of::<(usize, usize, String)>()),
            (arrays.as_ptr() as usize, arrays.as_ptr() as usize + arrays.capacity() * 8),
            (holders.as_ptr() as usize, holders.as_ptr() as usize + holders.capacity() * 24),
        ];
        each_piece(&not, |at, bytes| {
            let mut i = 0;
            while i + 8 <= bytes.len() {
                let v = u64::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3], bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]) as usize;
                if v >= low && v < high && holders.len() < 256 {
                    if let Some(which) = wanted.iter().position(|w| v >= w.0 && v < w.1) {
                        holders.push((at + i, v, which));
                    }
                }
                i += 8;
            }
        });
        say(format_args!("research: pass {pass}: {} words point at what was looked for", holders.len()));
        let mut next: Vec<(usize, usize, String)> = Vec::with_capacity(64);
        for (holder, value, which) in holders.iter().take(24) {
            let fixed = holder.wrapping_sub(base);
            let whose = if fixed < 0x1000_0000 { format!("IN THE GAME'S IMAGE at game+{fixed:#x}") } else { format!("at {holder:#x}") };
            say(format_args!(
                "research:   {whose} points {:+#x} into {}:{}",
                *value as i64 - wanted[*which].1 as i64 + 1,
                wanted[*which].2,
                words_around(*holder, 0x30, 0x50)
            ));
            if fixed >= 0x1000_0000 && next.len() < 24 {
                next.push((holder.saturating_sub(0x100), holder + 1, format!("the word at {holder:#x} (pass {pass})")));
            }
        }
        wanted = next;
    }
    say(format_args!("research: done in {:.1} s", started.elapsed().as_secs_f32()));
}

/// RESEARCH (test 7, 2026-12-07; reads only, writes to the log): where the scripts keep a saved
/// outfit. The save file is enciphered on disk; in the running game the scripts' variables are
/// plain. The outfit the user saved as Vicki in look 14 holds five known pieces (seen added by
/// the script: 5981b546, 222a479c:9dbbfb97, 11a1bdcf, b9871841, 54451fcd). On F6 every committed
/// read-write region of the process is searched, at every fourth byte, for 11a1bdcf; where at
/// least three of the other four stand within 0x200 bytes, the place is written down with the
/// distance of each from it. Only addresses and distances are written, no contents.
#[allow(dead_code)]
pub fn research_scan() {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery};
    const OTHERS: [u32; 4] = [0xb987_1841, 0x5445_1fcd, 0x5981_b546, 0x222a_479c];
    const VARIANT: u32 = 0x9dbb_fb97;
    const PLAIN: u32 = 0x44e2_1c90;
    const AROUND: usize = 0x200;
    let started = std::time::Instant::now();
    say(format_args!("research: F6: searching the game's memory for the outfit saved as Vicki in look 14 (it may take some seconds)"));
    let mut chunk = vec![0u8; 1 << 20];
    let ours = (chunk.as_ptr() as usize, chunk.as_ptr() as usize + chunk.len());
    let (mut at, mut regions, mut read, mut hits, mut told, mut shapes) = (0x1_0000usize, 0u32, 0u64, 0u32, 0u32, 0u32);
    let mut stopped = "";
    while at < 0x7fff_ffff_0000 {
        // SAFETY: a query of our own address space.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const c_void, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, size) = (info.BaseAddress as usize, info.RegionSize);
        if size == 0 {
            break;
        }
        if info.State == MEM_COMMIT && info.Protect == PAGE_READWRITE && !(base < ours.1 && base + size > ours.0) {
            regions += 1;
            let mut off = 0;
            while off < size {
                let n = (size - off).min(chunk.len());
                if mem::bytes(base + off, &mut chunk[..n]) {
                    read += n as u64;
                    let mut i = 0;
                    while i + 4 <= n {
                        if chunk[i] == 0xcf && chunk[i + 1] == 0xbd && chunk[i + 2] == 0xa1 && chunk[i + 3] == 0x11 {
                            hits += 1;
                            let place = base + off + i;
                            // The words around it, as far as they can be read.
                            let from = place.saturating_sub(AROUND).max(base);
                            let mut window = vec![0u8; (place + AROUND).min(base + size) - from];
                            if told < 80 && mem::bytes(from, &mut window) {
                                let word = |k: usize| u32::from_le_bytes([window[k], window[k + 1], window[k + 2], window[k + 3]]);
                                let mut near = String::new();
                                let (mut found, mut plain) = (0, 0);
                                for other in OTHERS.iter().chain([&VARIANT]) {
                                    let mut any = false;
                                    for k in (0..window.len().saturating_sub(3)).step_by(4) {
                                        if word(k) == *other {
                                            let far = (from + k) as i64 - place as i64;
                                            near.push_str(&format!(" {other:08x} at {far:+#x}"));
                                            any = true;
                                        }
                                    }
                                    if any && *other != VARIANT {
                                        found += 1;
                                    }
                                }
                                for k in (0..window.len().saturating_sub(3)).step_by(4) {
                                    if word(k) == PLAIN {
                                        plain += 1;
                                    }
                                }
                                // Test 8: where the five stand as consecutive 8-byte pairs in the
                                // order the script added them (the saved outfit itself, not the
                                // look's own list), the words around are written too: 0x100 before
                                // to 0x140 after, sixteen to a line, a dot for a zero.
                                //
                                // Test 9: those two places (8 bytes from piece to piece) were
                                // working copies and freed blocks. Written out now: every place
                                // where the next piece b9871841 stands some other distance d after
                                // and the piece before, 222a479c, the same distance before (seen:
                                // d = 0x18 and d = 0x80), 0x400 either side, and where 54451fcd
                                // stands within 0x4000.
                                let step = (1..=0x80usize).map(|k| k * 4).find(|d| mem::u32(place + d) == Some(OTHERS[0]));
                                let strict = step.is_some_and(|d| d != 8 && mem::u32(place.wrapping_sub(d)) == Some(OTHERS[3]));
                                if strict && shapes < 8 {
                                    shapes += 1;
                                    let d = step.unwrap_or(0);
                                    let wide = place.saturating_sub(0x4000).max(base);
                                    let mut far = vec![0u8; (place + 0x4000).min(base + size) - wide];
                                    let mut fifth = String::new();
                                    if mem::bytes(wide, &mut far) {
                                        for k in (0..far.len().saturating_sub(3)).step_by(4) {
                                            if u32::from_le_bytes([far[k], far[k + 1], far[k + 2], far[k + 3]]) == OTHERS[1] && fifth.len() < 120 {
                                                fifth.push_str(&format!(" {:+#x}", (wide + k) as i64 - place as i64));
                                            }
                                        }
                                    }
                                    say(format_args!("research: pieces {d:#x} apart at {place:#x}; 54451fcd within 0x4000 at:{}", if fifth.is_empty() { " nowhere" } else { &fifth }));
                                    let low = place.saturating_sub(0x400).max(base);
                                    let mut around = vec![0u8; (place + 0x400).min(base + size) - low];
                                    if mem::bytes(low, &mut around) {
                                        say(format_args!("research: at {place:#x} (region {base:#x}, {} KiB); the words around, from {:+#x}:", size / 1024, low as i64 - place as i64));
                                        for (row, words) in around.chunks(64).enumerate() {
                                            let mut text = String::new();
                                            for w in words.chunks_exact(4) {
                                                let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
                                                if v == 0 {
                                                    text.push_str(" .");
                                                } else {
                                                    text.push_str(&format!(" {v:x}"));
                                                }
                                            }
                                            say(format_args!("research:   {:+#06x}:{text}", (low + row * 64) as i64 - place as i64));
                                        }
                                    }
                                }
                                if found >= 3 {
                                    told += 1;
                                    say(format_args!(
                                        "research: 11a1bdcf at {place:#x} (region {base:#x}, {} KiB, type {:#x}):{near}; the plain variant 44e21c90 stands {plain} times within {AROUND:#x}",
                                        size / 1024,
                                        info.Type
                                    ));
                                }
                            }
                        }
                        i += 4;
                    }
                }
                off += n;
            }
        }
        at = base.saturating_add(size);
        if started.elapsed().as_secs() >= 90 {
            stopped = " (stopped after 90 s, not all of it searched)";
            break;
        }
    }
    say(format_args!(
        "research: search done in {:.1} s{stopped}: {regions} regions, {} MiB read, 11a1bdcf found {hits} times, {told} of them with at least three of the others near",
        started.elapsed().as_secs_f32(),
        read >> 20
    ));
}

/// Places the hooks, all at once with the game's other threads held.
pub fn install(base: usize) -> Result<(), String> {
    BASE.store(base, Relaxed);
    let mut patches: Vec<Patch> = vec![
        hook::hook_entry(base + APPLY_OUTFIT, &APPLY_OUTFIT_PROLOGUE, outfit_entered, "dress hook")?,
        hook::hook_entry(base + BUILD_PED, &BUILD_PED_PROLOGUE, build_entered, "build hook")?,
        // The call site is checked against the routine's address, so it is made before the
        // entry above is written (the call's bytes do not change).
        hook::redirect_call(base + WRAPPER_DRESS_SITE, base + APPLY_OUTFIT, dress_called, true, "repeat filter")?,
        hook::hook_entry(base + CREATE_PLAYER, &CREATE_PLAYER_PROLOGUE, create_entered, "session hook")?,
        hook::redirect_call(base + EVERY_FRAME_SITE, base + EVERY_FRAME_TARGET, tick, false, "every-frame hook")?,
    ];
    // RESEARCH (test 6): a watch on the composer's "add a piece". Left out if the bytes differ.
    match hook::hook_entry(base + ADD_PIECE, &ADD_PIECE_PROLOGUE, piece_added, "research: watch on add-a-piece") {
        Ok(patch) => patches.push(patch),
        Err(why) => say(format_args!("research: the watch on add-a-piece was not placed: {why}")),
    }
    // TEST 12: the finish of a state (watch, and the fix tried), and the dressing from a state.
    match hook::hook_entry(base + FINISH_STATE, &FINISH_STATE_PROLOGUE, state_finished, "test 12: finish-a-state") {
        Ok(patch) => patches.push(patch),
        Err(why) => say(format_args!("test 12: the hook on finish-a-state was not placed: {why}")),
    }
    // TEST 13: a state put together from a base and item states (same first bytes as the finish).
    match hook::hook_entry(base + MERGE_STATES, &FINISH_STATE_PROLOGUE, states_merged, "test 13: merge-states") {
        Ok(patch) => patches.push(patch),
        Err(why) => say(format_args!("test 13: the hook on merge-states was not placed: {why}")),
    }
    match hook::hook_entry(base + FROM_STATE, &FROM_STATE_PROLOGUE, state_put_on, "test 12: dress-from-state") {
        Ok(patch) => patches.push(patch),
        Err(why) => say(format_args!("test 12: the hook on dress-from-state was not placed: {why}")),
    }
    hook::write_live(&patches)?;
    say(format_args!("{} hooks placed (dress, build, repeat filter, session, every frame; research: add-a-piece, the watch)", patches.len()));
    Ok(())
}

/// Whether the bytes at every hook's place are as this game build has them (the runtime may
/// still be setting the code up right after the image appears).
pub fn code_ready(base: usize) -> bool {
    let check = |rva: usize, bytes: &[u8]| {
        let mut b = vec![0u8; bytes.len()];
        mem::bytes(base + rva, &mut b) && b == bytes
    };
    let call = |site: usize, target: usize| {
        let mut b = [0u8; 5];
        mem::bytes(base + site, &mut b) && hook::is_call_to(&b, base + site, base + target)
    };
    check(APPLY_OUTFIT, &APPLY_OUTFIT_PROLOGUE)
        && check(BUILD_PED, &BUILD_PED_PROLOGUE)
        && check(CREATE_PLAYER, &CREATE_PLAYER_PROLOGUE)
        && call(WRAPPER_DRESS_SITE, APPLY_OUTFIT)
        && call(EVERY_FRAME_SITE, EVERY_FRAME_TARGET)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_looks(core: &[u32], variant_per_look: &[&[u32]]) -> Vec<Pieces> {
        variant_per_look
            .iter()
            .enumerate()
            .map(|(i, extras)| {
                let mut p: Pieces = core.iter().map(|&c| (c, 0x44e2_1c90)).collect();
                p.extend(extras.iter().map(|&c| (c, 0x1000_0000 + i as u32)));
                p
            })
            .collect()
    }

    const MANDY_CORE: [u32; 26] = [
        0xda41_b1ae, 0x9342_c964, 0xadb2_06b7, 0x9a20_772d, 0x806b_7d17, 0x2d33_8191,
        0x7733_f39e, 0x8ee4_1e40, 0xbdee_046e, 0xa28d_f068, 0x14e0_819e, 0xe50b_1137,
        0xe2cf_81e3, 0x78db_dd55, 0x1959_e557, 0xa58d_2940, 0xe989_04df, 0x75d9_6b01,
        0xca9a_0cef, 0xba26_c63b, 0xe180_d739, 0x03ff_7512, 0x53f9_a174, 0x0a2d_00a2,
        0x72c8_3830, 0x5d78_8b10,
    ];

    const MANDY_LOOK0_EXTRAS: [u32; 13] = [
        0xf7b4_7268, 0xbcb9_eef9, 0x4c86_26cc, 0x2bef_8f94, 0x9a93_3fc0, 0x4f8b_73eb,
        0x00f9_06ae, 0xec48_7e52, 0xf239_9373, 0xe043_fc8f, 0x4ede_6da6, 0x5821_a41a,
        0xb88e_9961,
    ];

    const LUCIA_DAY_RELEASE: [u32; 31] = [
        0x07d2_7af3, 0x09ee_558b, 0x1058_a252, 0x117d_2b10, 0x144e_6ee3, 0x20b0_fcc8,
        0x2e50_b2e8, 0x343c_3d48, 0x3556_a951, 0x446b_58a5, 0x492e_ee75, 0x5305_781b,
        0x5ba5_864b, 0x72c8_3830, 0x776b_20b8, 0x9a20_772d, 0x9b09_8d4e, 0x9d40_f390,
        0x9df0_6b83, 0xadb2_06b7, 0xafa8_b4c2, 0xc370_5dc9, 0xc4a5_0ff5, 0xc59b_1098,
        0xa1d9_59d6, 0x375a_f2f1, 0xf4d3_656b, 0x4940_0ca6, 0x208b_d7c4, 0xe569_0c42,
        0xfc2e_f652,
    ];

    #[test]
    fn andrea_sharing_lucia_body_is_allowed_multi_and_single_look() {
        // Simulate Andrea sharing two hashes from LUCIA_BODY in her own body components.
        let mut andrea_core: Vec<u32> = MANDY_CORE[..24].to_vec();
        andrea_core.push(LUCIA_BODY[0]);
        andrea_core.push(LUCIA_BODY[5]);

        let sampled = make_looks(
            &andrea_core,
            &[
                &[0x1111_0001, 0x1111_0002, 0x1111_0003, 0x1111_0004],
                &[0x2222_0001, 0x2222_0002, 0x2222_0003, 0x2222_0004],
                &[0x3333_0001, 0x3333_0002, 0x3333_0003, 0x3333_0004],
            ],
        );
        let multi_profile = build_char_profile(&sampled, &sampled[0]);
        let single_profile = build_char_profile(&[], &sampled[0]);
        let own_body = build_own_core(0, &[LUCIA_DAY_RELEASE.iter().map(|&c| (c, 0x44e2_1c90)).collect()]);

        // Game wardrobe outfit on Andrea: retains her body + shared LUCIA_BODY components + new clothes.
        let mut game_outfit: Pieces = andrea_core.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        for i in 0..10u32 {
            game_outfit.push((0x9000_0000 + i, 0x44e2_1c90));
        }

        assert_eq!(
            classify_composed_outfit(0, Wardrobe::Auto, &game_outfit, &multi_profile, &own_body, None, None, None, &[]),
            OutfitAction::Allow
        );
        assert_eq!(
            classify_composed_outfit(0, Wardrobe::Auto, &game_outfit, &single_profile, &own_body, None, None, None, &[]),
            OutfitAction::Allow
        );
    }

    #[test]
    fn full_wardrobe_change_below_two_thirds_of_look0_is_allowed() {
        // Real Mandy core (26) + look 0 extras (13) = 39 pieces; wardrobe outfit drops to 24/39 (61.5%)
        // overall while retaining 23/26 (88.5%) of core body pieces.
        let look0: Pieces = MANDY_CORE
            .iter()
            .chain(MANDY_LOOK0_EXTRAS.iter())
            .map(|&c| (c, 0x44e2_1c90))
            .collect();
        let sampled = make_looks(
            &MANDY_CORE,
            &[
                &MANDY_LOOK0_EXTRAS,
                &[0x1111_0001, 0x1111_0002, 0x1111_0003, 0x1111_0004],
                &[0x2222_0001, 0x2222_0002, 0x2222_0003, 0x2222_0004],
            ],
        );
        let profile = build_char_profile(&sampled, &look0);
        let own_body = build_own_core(0, &[LUCIA_DAY_RELEASE.iter().map(|&c| (c, 0x44e2_1c90)).collect()]);

        // 23 of 26 core pieces + 14 wardrobe clothes = 37 pieces, only 24/39 (61.5%) overlap with look0.
        let mut wardrobe_outfit: Pieces = MANDY_CORE
            .iter()
            .filter(|&&c| c != 0x7733_f39e && c != 0x8ee4_1e40 && c != 0x0a2d_00a2)
            .map(|&c| (c, 0x44e2_1c90))
            .collect();
        wardrobe_outfit.push((MANDY_LOOK0_EXTRAS[7], 0x44e2_1c90));
        for i in 0..14u32 {
            wardrobe_outfit.push((0xa000_0000 + i, 0x44e2_1c90));
        }

        assert_eq!(
            classify_composed_outfit(0, Wardrobe::Auto, &wardrobe_outfit, &profile, &own_body, None, None, None, &[]),
            OutfitAction::Allow
        );
    }

    #[test]
    fn bodiless_floating_clothes_are_replaced() {
        // Vicki 21/35 (15/26 core), Raul 15/26, single-look 16/32 -> ReplaceWithWorn.
        let core: Vec<u32> = (0..26).map(|i| 0x5000_0000 + i).collect();
        let sampled = make_looks(&core, &[&[0x6000_0001, 0x6000_0002, 0x6000_0003, 0x6000_0004, 0x6000_0005, 0x6000_0006, 0x6000_0007, 0x6000_0008, 0x6000_0009], &[0x7000_0001, 0x7000_0002]]);
        let profile = build_char_profile(&sampled, &sampled[0]);
        let own_body = build_own_core(0, &[]);

        // 15 of 26 core + 6 clothes = 21 pieces (< 70% of 26 and < 26 total).
        let mut bodiless_vicki: Pieces = core[..15].iter().map(|&c| (c, 0x44e2_1c90)).collect();
        for i in 0..6u32 {
            bodiless_vicki.push((0x8000_0000 + i, 0x44e2_1c90));
        }
        assert!(matches!(
            classify_composed_outfit(0, Wardrobe::Auto, &bodiless_vicki, &profile, &own_body, None, None, None, &[]),
            OutfitAction::ReplaceWithWorn(_)
        ));

        // Raul-style 15 of 26.
        let raul_bodiless: Pieces = core[..15].iter().map(|&c| (c, 0x44e2_1c90)).collect();
        assert!(matches!(
            classify_composed_outfit(1, Wardrobe::On, &raul_bodiless, &profile, &[], None, None, None, &[]),
            OutfitAction::ReplaceWithWorn(_)
        ));

        // Single-look 16/32 (10 from look + 6 clothes).
        let single_look: Pieces = (0..32).map(|i| (0x9100_0000 + i, 0x44e2_1c90)).collect();
        let single_profile = build_char_profile(&[], &single_look);
        let mut single_bodiless: Pieces = single_look[..10].to_vec();
        for i in 0..6u32 {
            single_bodiless.push((0x9200_0000 + i, 0x44e2_1c90));
        }
        assert!(matches!(
            classify_composed_outfit(0, Wardrobe::Auto, &single_bodiless, &single_profile, &own_body, None, None, None, &[]),
            OutfitAction::ReplaceWithWorn(_)
        ));
    }

    #[test]
    fn hybrid_60_piece_story_outfit_strips_foreign_lucia_pieces() {
        // Real 60-piece outfit from Issue #1's log: 31 Mandy pieces + 5 LUCIA_BODY + 24 story pieces.
        let look0: Pieces = MANDY_CORE
            .iter()
            .chain(MANDY_LOOK0_EXTRAS.iter())
            .map(|&c| (c, 0x44e2_1c90))
            .collect();
        let sampled = make_looks(&MANDY_CORE, &[&MANDY_LOOK0_EXTRAS, &[0x1111_0001]]);
        let profile = build_char_profile(&sampled, &look0);
        let own_body = build_own_core(0, &[LUCIA_DAY_RELEASE.iter().map(|&c| (c, 0x44e2_1c90)).collect()]);

        let p60: [u32; 60] = [
            0xd5c94f6b, 0xda41b1ae, 0x9342c964, 0xadb206b7, 0x9a20772d, 0x806b7d17, 0x2d338191, 0xbdee046e,
            0xa28df068, 0x14e0819e, 0xe50b1137, 0xe2cf81e3, 0x78dbdd55, 0x1959e557, 0xa58d2940, 0xe98904df,
            0x75d96b01, 0xca9a0cef, 0xba26c63b, 0xe180d739, 0x03ff7512, 0x53f9a174, 0xec487e52, 0x7733f39e,
            0x8ee41e40, 0x0a2d00a2, 0x72c83830, 0xf2399373, 0x4ede6da6, 0x5821a41a, 0xb88e9961, 0x5d788b10,
            0x9d40f390, 0xc3705dc9, 0x7010c858, 0xa187dec1, 0x3d38c670, 0x9b098d4e, 0x144e6ee3, 0x343c3d48,
            0x07d27af3, 0x492eee75, 0x4f4a1246, 0x6539db49, 0xc3a087dc, 0xb9691420, 0xae5fbb26, 0xdd542b8a,
            0x3cab7c2a, 0x05266cc2, 0x005b8e02, 0x70dae552, 0xa91a1d63, 0x2e50b2e8, 0x5305781b, 0x776b20b8,
            0x57a44e85, 0x6b138f66, 0x568c336a, 0x311dcee0,
        ];
        let p60_pieces: Pieces = p60.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        match classify_composed_outfit(0, Wardrobe::Auto, &p60_pieces, &profile, &own_body, None, None, None, &[]) {
            OutfitAction::StripForeignBody(stripped) => {
                for &lb in &[0x9b09_8d4e, 0x144e_6ee3, 0x343c_3d48, 0x07d2_7af3, 0x492e_ee75] {
                    assert!(!stripped.iter().any(|&(c, _)| c == lb), "foreign LUCIA_BODY {lb:08x} was not stripped");
                }
                assert!(stripped.iter().any(|&(c, _)| c == 0xd5c9_4f6b));
                assert!(stripped.iter().any(|&(c, _)| c == 0xda41_b1ae));
            }
            other => panic!("expected StripForeignBody, got {other:?}"),
        }
    }

    #[test]
    fn pure_lucia_story_and_wardrobe_outfits_rebase_onto_character() {
        let look0: Pieces = MANDY_CORE
            .iter()
            .chain(MANDY_LOOK0_EXTRAS.iter())
            .map(|&c| (c, 0x44e2_1c90))
            .collect();
        let sampled = make_looks(&MANDY_CORE, &[&MANDY_LOOK0_EXTRAS, &[0x1111_0001]]);
        let profile = build_char_profile(&sampled, &look0);

        let lucia_day_release: Pieces = LUCIA_DAY_RELEASE.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        let mut lucia_other_look: Pieces = LUCIA_DAY_RELEASE[..24].iter().map(|&c| (c, 0x44e2_1c90)).collect();
        lucia_other_look.extend([
            (0xe043_fc8f, 0x44e2_1c90),
            (0xf7b4_7268, 0x0ca9_532a),
            (0xbcb9_eef9, 0x44e2_1c90),
            (0x4c86_26cc, 0x44e2_1c90),
            (0x2bef_8f94, 0x44e2_1c90),
            (0x9a93_3fc0, 0x44e2_1c90),
            (0x00f9_06ae, 0x44e2_1c90),
        ]);
        let own_body = build_own_core(0, &[lucia_day_release.clone(), lucia_other_look]);

        // Case A: Day Release outfit (0x5fb2b7e4) on Lucia's body.
        match classify_composed_outfit(0, Wardrobe::Auto, &lucia_day_release, &profile, &own_body, None, None, None, &[]) {
            OutfitAction::RebaseOntoCharacter(merged) => {
                assert!(merged.iter().any(|&(c, _)| c == MANDY_CORE[0]));
                assert!(merged.iter().any(|&(c, _)| c == 0xa1d9_59d6));
                assert!(!merged.iter().any(|&(c, _)| LUCIA_BODY.contains(&c)));
            }
            other => panic!("expected RebaseOntoCharacter, got {other:?}"),
        }

        // Case B: Wardrobe outfit composed on Lucia's body before save & load, with an extra dress piece.
        let mut pre_load_wardrobe = lucia_day_release.clone();
        pre_load_wardrobe.push((0xd5c9_4f6b, 0x1234_5678));
        // Registry BASE still holds Lucia's body, so verify_registry_base must reject it.
        assert!(verify_registry_base(&lucia_day_release, 0, &profile, &own_body).is_none());
        match classify_composed_outfit(0, Wardrobe::Auto, &pre_load_wardrobe, &profile, &own_body, None, None, None, &[]) {
            OutfitAction::RebaseOntoCharacter(merged) => {
                assert!(merged.iter().any(|&(c, v)| c == 0xd5c9_4f6b && v == 0x1234_5678));
                assert!(merged.iter().any(|&(c, _)| c == MANDY_CORE[0]));
                assert!(!merged.iter().any(|&(c, _)| LUCIA_BODY.contains(&c)));
            }
            other => panic!("expected RebaseOntoCharacter, got {other:?}"),
        }
    }

    #[test]
    fn bare_lucia_body_with_no_clothes_is_replaced() {
        let sampled = make_looks(&MANDY_CORE, &[&MANDY_LOOK0_EXTRAS, &[0x1111_0001]]);
        let profile = build_char_profile(&sampled, &sampled[0]);
        let lucia_day_release: Pieces = LUCIA_DAY_RELEASE.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        let lucia_other: Pieces = LUCIA_DAY_RELEASE[..24].iter().map(|&c| (c, 0x44e2_1c90)).collect();
        let own_body = build_own_core(0, &[lucia_day_release.clone(), lucia_other]);

        // Only Lucia's own body pieces, zero clothes.
        assert!(matches!(
            classify_composed_outfit(0, Wardrobe::Auto, &lucia_day_release[..24], &profile, &own_body, None, None, None, &[]),
            OutfitAction::ReplaceWithWorn("lead body with no clothes")
        ));
    }

    #[test]
    fn live_switch_between_swapped_characters_replaces_stale_prev_base() {
        // Switching from Isabella -> Andy in the same session before saving & loading:
        // stale outfits built on the previous swapped character's body must be replaced cleanly
        // with the new character's full worn look rather than mixing hair/pieces across NPCs.
        let isabella_core: Vec<u32> = (0..24).map(|i| 0x4000_0000 + i).collect();
        let andy_sampled = make_looks(&MANDY_CORE, &[&MANDY_LOOK0_EXTRAS, &[0x1111_0001]]);
        let andy_profile = build_char_profile(&andy_sampled, &andy_sampled[0]);
        let own_body = build_own_core(0, &[]);

        // Game sends a wardrobe outfit based on Isabella's body + 2 clothes pieces.
        let mut isabella_wardrobe: Pieces = isabella_core.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        isabella_wardrobe.push((0xdead_0001, 0x9999_0001));
        isabella_wardrobe.push((0xdead_0002, 0x9999_0002));

        assert!(matches!(
            classify_composed_outfit(
                0,
                Wardrobe::Auto,
                &isabella_wardrobe,
                &andy_profile,
                &own_body,
                None,
                None,
                Some(&isabella_core),
                &[],
            ),
            OutfitAction::ReplaceWithWorn("previous character base")
        ));
    }

    #[test]
    fn lead_body_rebase_without_verified_base_preserves_hair() {
        // When Andy's profile only has a 17-piece shared core across looks, non-core hair pieces
        // in look 0 (`look_pieces`) must still be preserved when re-basing a lead-body outfit
        // before a save/load refresh (`verified_base = None`).
        let andy_core: Vec<u32> = (0..17).map(|i| 0xa000_0000 + i).collect();
        let hair_piece: u32 = 0x41c0_cd39;
        let sampled = make_looks(&andy_core, &[&[hair_piece, 0xcc8f_05f5], &[0xb000_0001]]);
        let andy_profile = build_char_profile(&sampled, &sampled[0]);
        assert_eq!(andy_profile.core_pieces.len(), 17);
        assert_eq!(andy_profile.look_pieces.len(), 19);

        let lucia_look0: Pieces = LUCIA_DAY_RELEASE.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        let own_body = build_own_core(0, &[lucia_look0]);

        let mut game_outfit: Pieces = LUCIA_DAY_RELEASE.iter().take(12).map(|&c| (c, 0x44e2_1c90)).collect();
        game_outfit.push((0xd5c9_4f6b, 0x1234_5678));

        match classify_composed_outfit(0, Wardrobe::Auto, &game_outfit, &andy_profile, &own_body, None, None, None, &[]) {
            OutfitAction::RebaseOntoCharacter(merged) => {
                assert!(merged.iter().any(|&(c, _)| c == hair_piece));
                assert!(merged.iter().any(|&(c, v)| c == 0xd5c9_4f6b && v == 0x1234_5678));
                assert!(merged.iter().any(|&(c, _)| c == andy_core[0]));
            }
            other => panic!("expected RebaseOntoCharacter, got {other:?}"),
        }
    }

    #[test]
    fn way_back_to_lucia_does_not_false_positive_on_andrea_outfit() {
        let lucia_look0: Pieces = LUCIA_DAY_RELEASE.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        let own_core = build_own_core(0, &[lucia_look0.clone()]);

        // Andrea outfit sharing 2 LUCIA_BODY components is NOT Lucia's own outfit -> must restore Lucia.
        let mut andrea_outfit: Pieces = MANDY_CORE[..20].iter().map(|&c| (c, 0x44e2_1c90)).collect();
        andrea_outfit.push((LUCIA_BODY[0], 0x44e2_1c90));
        andrea_outfit.push((LUCIA_BODY[5], 0x44e2_1c90));
        assert!(!is_lucias_own_outfit(&andrea_outfit, &own_core));

        // Lucia's real outfit IS recognized as Lucia's own.
        assert!(is_lucias_own_outfit(&lucia_look0, &own_core));
    }

    #[test]
    fn stale_similar_npc_partial_base_is_replaced() {
        // Model Andy's 17-piece core and a stale 12-piece partial base from another female NPC
        // (Isabella) sharing 10 generic female hashes + 6 clothes -> 18 pieces (58.8% match).
        let generic_female: [u32; 10] = [
            0xadb2_06b7, 0x9a20_772d, 0xed03_0e9a, 0x917f_47d3, 0x53f9_a174,
            0x1283_a1ae, 0xe619_434a, 0xe2cf_81e3, 0x776b_20b8, 0x72c8_3830,
        ];
        let mut andy_core: Vec<u32> = generic_female.to_vec();
        andy_core.extend((0..7).map(|i| 0xa000_0100 + i));
        let sampled = make_looks(&andy_core, &[&[0xb000_0001], &[0xb000_0002]]);
        let profile = build_char_profile(&sampled, &sampled[0]);
        let own_body = build_own_core(0, &[]);

        // Case A: 10/17 shared generic pieces + 2 Isabella-specific + 6 clothes = 18 pieces.
        let mut stale_10_of_17: Pieces = generic_female.iter().map(|&c| (c, 0x44e2_1c90)).collect();
        stale_10_of_17.push((0xc000_0001, 0x44e2_1c90));
        stale_10_of_17.push((0xc000_0002, 0x44e2_1c90));
        for i in 0..6u32 {
            stale_10_of_17.push((0xd000_0000 + i, 0x44e2_1c90));
        }
        assert!(matches!(
            classify_composed_outfit(0, Wardrobe::Auto, &stale_10_of_17, &profile, &own_body, None, None, None, &[]),
            OutfitAction::ReplaceWithWorn("bodiless")
        ));

        // Case B: 12/17 (70.6%) + 6 clothes = 18 pieces -> still rejected under the 75% threshold.
        let mut stale_12_of_17: Pieces = andy_core[..12].iter().map(|&c| (c, 0x44e2_1c90)).collect();
        for i in 0..6u32 {
            stale_12_of_17.push((0xd000_0000 + i, 0x44e2_1c90));
        }
        assert!(matches!(
            classify_composed_outfit(0, Wardrobe::Auto, &stale_12_of_17, &profile, &own_body, None, None, None, &[]),
            OutfitAction::ReplaceWithWorn("bodiless")
        ));
    }

    #[test]
    fn stale_registry_base_during_live_preview_rebases_cleanly_without_old_body() {
        // Stale 0x10025 holds Andy's 20-piece body; user previews Alicia and a clothing script
        // merges stale Andy base + 5 Alicia clothes + script piece c3a087dc:69b66474.
        let andy_stale_base: Pieces = (0..20).map(|i| (0xa100_0000 + i, 0x44e2_1c90)).collect();
        let alicia_core: Vec<u32> = (0..20).map(|i| 0xb100_0000 + i).collect();
        let alicia_hair: [u32; 2] = [0xb200_0001, 0xb200_0002];
        let alicia_clothes: [u32; 5] = [0xee34_64f3, 0x88d3_58fe, 0xea01_734b, 0x359d_86fa, 0xc514_d9f1];
        let sampled = make_looks(
            &alicia_core,
            &[&[alicia_hair[0], alicia_hair[1], alicia_clothes[0], alicia_clothes[1]], &[0xb300_0001]],
        );
        let alicia_profile = build_char_profile(&sampled, &sampled[0]);
        let own_body = build_own_core(0, &[]);

        let mut script_outfit = andy_stale_base.clone();
        for &c in &alicia_clothes {
            script_outfit.push((c, 0x44e2_1c90));
        }
        script_outfit.push((0xc3a0_87dc, 0x69b6_6474));

        match classify_composed_outfit(
            0,
            Wardrobe::Auto,
            &script_outfit,
            &alicia_profile,
            &own_body,
            None,
            Some(&andy_stale_base),
            None,
            &[],
        ) {
            OutfitAction::RebaseOntoCharacter(merged) => {
                assert!(merged.iter().any(|&(c, _)| c == alicia_core[0]));
                assert!(merged.iter().any(|&(c, _)| c == alicia_hair[0]));
                assert!(merged.iter().any(|&(c, v)| c == 0xc3a0_87dc && v == 0x69b6_6474));
                assert!(!merged.iter().any(|p| andy_stale_base.contains(p)));
            }
            other => panic!("expected RebaseOntoCharacter, got {other:?}"),
        }
    }

    #[test]
    fn accumulated_previous_preview_npc_pieces_are_stripped_on_rebase() {
        // After previewing 9 NPCs, the game's watcher accumulates old NPC pieces into `0x1003c`
        // alongside stale Andy `0x10025` + `c3a087dc:69b66474` while previewing Cellerica Jenna.
        let andy_stale_base: Pieces = (0..20).map(|i| (0xa100_0000 + i, 0x44e2_1c90)).collect();
        let jenna_core: Vec<u32> = (0..20).map(|i| 0xc100_0000 + i).collect();
        let jenna_hair: [u32; 2] = [0xc200_0001, 0xc200_0002];
        let sampled = make_looks(&jenna_core, &[&jenna_hair, &[0xc300_0001]]);
        let jenna_profile = build_char_profile(&sampled, &sampled[0]);
        let own_body = build_own_core(0, &[]);

        let mut foreign_npc: Vec<u32> = vec![
            0x87cb_d03d, 0xad9b_ce09, 0xf087_0703, 0x479f_6701, 0x18de_412a, 0xaea0_7451,
            0xbd6f_96d3, 0x77d8_d6b2, 0xc1f6_739e, 0x9603_ba70, 0x74ce_0d3d,
        ];
        foreign_npc.sort_unstable();

        let mut contaminated_outfit = andy_stale_base.clone();
        for &c in &foreign_npc {
            contaminated_outfit.push((c, 0x44e2_1c90));
        }
        contaminated_outfit.push((0xc3a0_87dc, 0x69b6_6474));

        match classify_composed_outfit(
            0,
            Wardrobe::Auto,
            &contaminated_outfit,
            &jenna_profile,
            &own_body,
            None,
            Some(&andy_stale_base),
            None,
            &foreign_npc,
        ) {
            OutfitAction::RebaseOntoCharacter(merged) => {
                assert!(merged.iter().any(|&(c, _)| c == jenna_core[0]));
                assert!(merged.iter().any(|&(c, _)| c == jenna_hair[0]));
                assert!(merged.iter().any(|&(c, v)| c == 0xc3a0_87dc && v == 0x69b6_6474));
                assert!(!merged.iter().any(|p| andy_stale_base.contains(p)));
                assert!(!merged.iter().any(|&(c, _)| foreign_npc.binary_search(&c).is_ok()));
            }
            other => panic!("expected RebaseOntoCharacter, got {other:?}"),
        }
    }

    #[test]
    fn rebased_cache_rotates_fresh_states_and_releases_old_ones() {
        let mut rb = RebasedCache::new();
        let k1 = (0x1111_1111, 0xaaaa_0001, 0x100, 0, 0);
        let k2 = (0x2222_2222, 0xaaaa_0002, 0x200, 0, 0);
        let k3 = (0x3333_3333, 0xaaaa_0003, 0x300, 0, 0);

        // Fresh cache misses and schedules nothing for release in buffer slot 0.
        assert_eq!(rb.hit(k1), None);
        assert_eq!(rb.plan_replace(), ([None, None], 0, 0));

        rb.prev_state = 0;
        rb.state = 0x10043;
        rb.look_bufs[0] = 0x1000;
        rb.active_buf = 0;
        rb.cached_key = Some(k1);
        rb.output_header = Some(0xdead_beef_0000_0001);
        assert_eq!(rb.hit(k1), Some(0x1000));

        // Second key keeps state 0x10043 alive in prev_state and uses alternating buffer slot 1.
        assert_eq!(rb.hit(k2), None);
        assert_eq!(rb.plan_replace(), ([None, None], 0x10043, 1));

        rb.prev_state = 0x10043;
        rb.state = 0x20043;
        rb.look_bufs[1] = 0x2000;
        rb.active_buf = 1;
        rb.cached_key = Some(k2);
        rb.output_header = Some(0xdead_beef_0000_0002);
        assert_eq!(rb.hit(k2), Some(0x2000));

        // Third key releases the 2-outfits-old state 0x10043 while keeping 0x20043 alive.
        assert_eq!(rb.hit(k3), None);
        assert_eq!(rb.plan_replace(), ([Some(0x10043), None], 0x20043, 0));

        // invalidate() drops key/header match while preserving state handles for cleanup.
        rb.invalidate();
        assert_eq!(rb.hit(k2), None);
        assert_eq!(rb.state, 0x20043);
        assert_eq!(rb.prev_state, 0x10043);

        // Session reset (stale = true) schedules both states for release.
        rb.stale = true;
        assert_eq!(rb.hit(k2), None);
        assert_eq!(rb.plan_replace(), ([Some(0x10043), Some(0x20043)], 0, 0));
    }

    #[test]
    fn mission_overlay_strips_foreign_lucia_body_pieces_before_merge() {
        let rosella_base_0x10025: Pieces = vec![
            (0x95a4_6945, 0x44e2_1c90),
            (0xb079_0ce1, 0x44e2_1c90),
            (0x7591_e5fa, 0x44e2_1c90),
            (0x0d7a_e909, 0x44e2_1c90),
            (0xadb2_06b7, 0x44e2_1c90),
            (0x9a20_772d, 0x44e2_1c90),
            (0x806b_7d17, 0x44e2_1c90),
            (0x2d33_8191, 0x44e2_1c90),
            (0xed03_0e9a, 0x44e2_1c90),
            (0x4d15_6356, 0x44e2_1c90),
            (0xa0c8_a80f, 0x44e2_1c90),
            (0x70a7_3b32, 0x44e2_1c90),
            (0x55a0_8b23, 0x44e2_1c90),
            (0xc867_9107, 0x44e2_1c90),
            (0xd101_d677, 0x44e2_1c90),
            (0xc275_d7b4, 0x44e2_1c90),
            (0x0ff1_d707, 0x44e2_1c90),
            (0x76dc_7729, 0x44e2_1c90),
            (0xe0ca_00f5, 0x44e2_1c90),
            (0x78db_dd55, 0x44e2_1c90),
            (0x110c_d8f4, 0x44e2_1c90),
            (0xa1c5_ccdd, 0x44e2_1c90),
            (0x776b_20b8, 0x44e2_1c90),
            (0x72c8_3830, 0x44e2_1c90),
            (0x2a47_de63, 0x44e2_1c90),
            (0x9d40_f390, 0x44e2_1c90),
        ];
        let mut rosella_look = rosella_base_0x10025.clone();
        rosella_look.extend_from_slice(&[
            (0x15f3_c68d, 0x44e2_1c90),
            (0xbfc1_509a, 0x44e2_1c90),
            (0x97ae_8c4b, 0x44e2_1c90),
            (0x142c_a875, 0x44e2_1c90),
            (0xcb5b_a5db, 0x44e2_1c90),
            (0x88d3_58fe, 0x44e2_1c90),
        ]);
        let profile = build_char_profile(&[], &rosella_look);

        let mut own_body = vec![
            0x07d2_7af3,
            0x09ee_558b,
            0x1058_a252,
            0x117d_2b10,
            0x144e_6ee3,
            0x20b0_fcc8,
            0x2e50_b2e8,
            0x343c_3d48,
            0x3556_a951,
            0x446b_58a5,
            0x492e_ee75,
            0x4940_0ca6,
            0x5305_781b,
            0x5ba5_864b,
            0x9b09_8d4e,
            0x9df0_6b83,
            0xafa8_b4c2,
            0xc370_5dc9,
            0xc4a5_0ff5,
            0xc59b_1098,
        ];
        own_body.sort_unstable();

        assert!(verify_registry_base(&rosella_base_0x10025, 0, &profile, &own_body).is_some());

        let jason_base: Pieces = (0..37u32).map(|i| (0x025f_155a + i, 0x44e2_1c90)).collect();
        assert!(verify_registry_base(&jason_base, 0, &profile, &own_body).is_none());

        let overlay_6004f: Pieces = vec![
            (0xc370_5dc9, 0x44e2_1c90),
            (0xadb2_06b7, 0x44e2_1c90),
            (0x9b09_8d4e, 0x44e2_1c90),
            (0x144e_6ee3, 0x44e2_1c90),
            (0x9a20_772d, 0x44e2_1c90),
            (0x0bf1_ad68, 0x0000_0000),
            (0x343c_3d48, 0x44e2_1c90),
            (0x07d2_7af3, 0x44e2_1c90),
            (0x492e_ee75, 0x44e2_1c90),
            (0xee5b_a3e6, 0x0000_0000),
            (0x2e50_b2e8, 0x44e2_1c90),
            (0x20b0_fcc8, 0x44e2_1c90),
            (0x117d_2b10, 0x44e2_1c90),
            (0x09ee_558b, 0x44e2_1c90),
            (0x3556_a951, 0x44e2_1c90),
            (0xc59b_1098, 0x44e2_1c90),
            (0x5305_781b, 0x44e2_1c90),
            (0x9d40_f390, 0x44e2_1c90),
            (0x9a87_447a, 0x0000_0000),
            (0x776b_20b8, 0x44e2_1c90),
            (0x72c8_3830, 0x44e2_1c90),
            (0x9df0_6b83, 0x44e2_1c90),
            (0xc4a5_0ff5, 0x44e2_1c90),
            (0x1058_a252, 0x44e2_1c90),
            (0x5ba5_864b, 0x44e2_1c90),
            (0x6e31_f6b6, 0x0000_0000),
            (0x4940_0ca6, 0x44e2_1c90),
            (0x446b_58a5, 0x44e2_1c90),
            (0x3a30_a5f3, 0x0000_0000),
            (0xc3a0_87dc, 0x84ad_9a62),
            (0x4f4a_1246, 0x44e2_1c90),
            (0x6539_db49, 0x44e2_1c90),
            (0x843b_3916, 0xa087_2cbe),
            (0xafa8_b4c2, 0x44e2_1c90),
            (0xc616_dc84, 0x44e2_1c90),
            (0xf92e_c956, 0x44e2_1c90),
            (0x3e8d_9b11, 0x44e2_1c90),
            (0x40ed_cda1, 0x0000_0000),
        ];

        let cleaned = strip_foreign_overlay_pieces(0, &overlay_6004f, &profile, &own_body)
            .expect("mission overlay 0x6004f should strip Lucia body pieces");

        let removed = [
            0xc370_5dc9, 0x9b09_8d4e, 0x144e_6ee3, 0x343c_3d48, 0x07d2_7af3,
            0x492e_ee75, 0x2e50_b2e8, 0x20b0_fcc8, 0x117d_2b10, 0x09ee_558b,
            0x3556_a951, 0xc59b_1098, 0x5305_781b, 0x9df0_6b83, 0xc4a5_0ff5,
            0x1058_a252, 0x5ba5_864b, 0x4940_0ca6, 0x446b_58a5, 0xafa8_b4c2,
        ];
        for c in removed {
            assert!(!cleaned.iter().any(|&(pc, _)| pc == c), "expected {c:#x} to be stripped");
        }
        assert!(!cleaned.iter().any(|&(_, v)| v == 0), "expected v==0 preset/group expander macros to be stripped");
        let stripped_macros = [
            0x40ed_cda1, 0x0bf1_ad68, 0xee5b_a3e6, 0x9a87_447a, 0x6e31_f6b6, 0x3a30_a5f3,
        ];
        for c in stripped_macros {
            assert!(!cleaned.iter().any(|&(pc, _)| pc == c), "expected macro {c:#x} to be stripped");
        }

        let kept_clothes = [
            (0xc3a0_87dc, 0x84ad_9a62),
            (0x4f4a_1246, 0x44e2_1c90),
            (0x6539_db49, 0x44e2_1c90),
            (0x843b_3916, 0xa087_2cbe),
            (0xc616_dc84, 0x44e2_1c90),
            (0xf92e_c956, 0x44e2_1c90),
            (0x3e8d_9b11, 0x44e2_1c90),
        ];
        for piece in kept_clothes {
            assert!(cleaned.contains(&piece), "expected {:08x}:{:08x} to be kept", piece.0, piece.1);
        }

        // Normal small overlays (freeroam clothes 0x10033 and 1-piece overlay 0x10021) are left untouched.
        let freeroam_clothes: Pieces = vec![
            (0xbfc1_509a, 0x44e2_1c90),
            (0x15f3_c68d, 0x44e2_1c90),
            (0x97ae_8c4b, 0x44e2_1c90),
            (0x142c_a875, 0x44e2_1c90),
            (0x88d3_58fe, 0x44e2_1c90),
            (0xc3a0_87dc, 0x69b6_6474),
        ];
        assert_eq!(strip_foreign_overlay_pieces(0, &freeroam_clothes, &profile, &own_body), None);
        assert_eq!(strip_foreign_overlay_pieces(0, &[(0xf92e_c956, 0x44e2_1c90)], &profile, &own_body), None);
    }
}
