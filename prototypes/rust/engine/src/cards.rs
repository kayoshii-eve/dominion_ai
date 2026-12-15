pub type Kind = u8;

pub const MAX_KINDS: usize = 32;

pub const ACTION: u8 = 1;
pub const TREASURE: u8 = 2;
pub const VICTORY: u8 = 4;
pub const CURSE_TYPE: u8 = 8;
pub const ATTACK: u8 = 16;
pub const REACTION: u8 = 32;
pub const DURATION: u8 = 64;
pub const COMMAND: u8 = 128;

pub struct CardDef {
    pub name: &'static str,
    pub cost: u8,
    pub potion_cost: bool,
    pub types: u8,
    pub coins: u8,
    pub potions: u8,
    pub vp: i8,
    pub pile: u8,
}

const fn card(name: &'static str, cost: u8, types: u8, pile: u8) -> CardDef {
    CardDef { name, cost, potion_cost: false, types, coins: 0, potions: 0, vp: 0, pile }
}

pub const COPPER: Kind = 0;
pub const SILVER: Kind = 1;
pub const GOLD: Kind = 2;
pub const POTION: Kind = 3;
pub const ESTATE: Kind = 4;
pub const DUCHY: Kind = 5;
pub const PROVINCE: Kind = 6;
pub const CURSE: Kind = 7;
pub const VILLAGE: Kind = 8;
pub const SMITHY: Kind = 9;
pub const CELLAR: Kind = 10;
pub const MOAT: Kind = 11;
pub const MILITIA: Kind = 12;
pub const WITCH: Kind = 13;
pub const THRONE_ROOM: Kind = 14;
pub const CARAVAN: Kind = 15;
pub const BAND_OF_MISFITS: Kind = 16;
pub const POSSESSION: Kind = 17;

pub static CARDS: &[CardDef] = &[
    CardDef { coins: 1, ..card("Copper", 0, TREASURE, 46) },
    CardDef { coins: 2, ..card("Silver", 3, TREASURE, 40) },
    CardDef { coins: 3, ..card("Gold", 6, TREASURE, 30) },
    CardDef { potions: 1, ..card("Potion", 4, TREASURE, 16) },
    CardDef { vp: 1, ..card("Estate", 2, VICTORY, 8) },
    CardDef { vp: 3, ..card("Duchy", 5, VICTORY, 8) },
    CardDef { vp: 6, ..card("Province", 8, VICTORY, 8) },
    CardDef { vp: -1, ..card("Curse", 0, CURSE_TYPE, 10) },
    card("Village", 3, ACTION, 10),
    card("Smithy", 4, ACTION, 10),
    card("Cellar", 2, ACTION, 10),
    card("Moat", 2, ACTION | REACTION, 10),
    card("Militia", 4, ACTION | ATTACK, 10),
    card("Witch", 5, ACTION | ATTACK, 10),
    card("Throne Room", 4, ACTION, 10),
    card("Caravan", 4, ACTION | DURATION, 10),
    card("Band of Misfits", 5, ACTION | COMMAND, 10),
    CardDef { potion_cost: true, ..card("Possession", 6, ACTION, 10) },
];

pub const STARTING: [(Kind, u8); 2] = [(COPPER, 7), (ESTATE, 3)];

pub fn is(kind: Kind, types: u8) -> bool {
    CARDS[kind as usize].types & types != 0
}
