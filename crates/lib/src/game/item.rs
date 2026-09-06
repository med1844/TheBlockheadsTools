use super::{
    super::util::{
        gzip::{compress_into, decompress},
        plist::to_xml_plist,
    },
    dynamic_object::{AnyDynamicObject, DynamicObjectError},
};
use num_enum::TryFromPrimitive;
use serde::{Deserialize, Serialize};
use serde_repr::{Deserialize_repr, Serialize_repr};
use snafu::prelude::*;
use std::ops::{Deref, DerefMut};
use strum::{EnumIter, IntoStaticStr};

mod color {
    use super::{Snafu, TryFromPrimitive};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use snafu::ResultExt;

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, TryFromPrimitive)]
    #[repr(u8)]
    pub enum PigmentColor {
        #[default]
        Transparent = 0,
        MarbleWhite = 1,
        CarbonBlack = 2,
        RedOchre = 3,
        IndianYellow = 4,
        UltraMarineBlue = 5,
        EmeraldGreen = 6,
        TyrianPurple = 7,
        CopperBlue = 8,
    }

    #[derive(Debug, Snafu)]
    pub enum ColorError {
        #[snafu(display("Invalid color type ID {id}"))]
        InvalidColorTypeId {
            id: u8,
            source: num_enum::TryFromPrimitiveError<PigmentColor>,
        },
    }

    #[derive(Debug, Clone, Copy, Default, PartialEq)]
    pub struct PigmentColors {
        pub pigments: [PigmentColor; Self::MAX_COLORS],
    }

    impl PigmentColors {
        pub const MAX_COLORS: usize = 3;

        pub fn encode_colors(&self) -> u16 {
            let mut color_bits = 0;
            for color in self.pigments.into_iter() {
                color_bits <<= 4;
                color_bits |= color as u16;
            }
            color_bits << 4
        }

        pub fn decode_colors(mut color_bits: u16) -> Result<Self, ColorError> {
            let mut colors = [PigmentColor::Transparent; _];
            color_bits >>= 4;
            for color_mut in colors.iter_mut().rev() {
                *color_mut = PigmentColor::try_from((color_bits & 0b1111) as u8)
                    .with_context(|e| InvalidColorTypeIdSnafu { id: e.number })?;
                color_bits >>= 4;
            }
            Ok(Self { pigments: colors })
        }
    }
    impl Serialize for PigmentColors {
        fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: Serializer,
        {
            serializer.serialize_u16(self.encode_colors())
        }
    }

    impl<'de> Deserialize<'de> for PigmentColors {
        fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where
            D: Deserializer<'de>,
        {
            let bits = u16::deserialize(deserializer)?;
            Ok(Self::decode_colors(bits).unwrap_or_default())
        }
    }
}
pub use color::{ColorError, PigmentColor, PigmentColors};

#[derive(Debug, Snafu)]
pub enum ItemError {
    #[snafu(display("Invalid item type ID {id}"))]
    InvalidItemTypeId {
        id: u16,
        source: num_enum::TryFromPrimitiveError<ItemType>,
    },
    #[snafu(display("Failed to decode u16 color {color}"))]
    DecodeColor { color: u16, source: ColorError },
    #[snafu(display("Failed to deserialize extra bytes as plist::Dictionary"))]
    DeserializeExtra { source: plist::Error },
    #[snafu(display("Failed to serialize extra plist::Dictionary to bytes"))]
    SerializeExtra { source: plist::Error },
    #[snafu(display("Failed to load subItem slots"))]
    LoadSubItems { source: Box<ItemError> },
    #[snafu(display("Failed to save subItem slots"))]
    SaveSubItems { source: Box<ItemError> },
    #[snafu(display("Failed to load dynamicObjectSaveDict as AnyDynamicObject"))]
    LoadDynObjSaveDict { source: DynamicObjectError },
    #[snafu(display("Failed to save AnyDynamicObject to dynamicObjectSaveDict"))]
    SaveDynObjSaveDict { source: DynamicObjectError },
    #[snafu(display(
        "Item data too short: expected at least 8 bytes, got {got} bytes, data: {data:?}"
    ))]
    ItemDataTooShort { got: usize, data: Vec<u8> },
    #[snafu(display("Failed to decompress item extra as gzip"))]
    DecompressExtraBytes { source: std::io::Error },
    #[snafu(display("Failed to compress item extra as gzip"))]
    CompressExtraBytes { source: std::io::Error },
    #[snafu(display(
        "Failed to parse {type_name} because input value is not {target_structure}: {value:?}"
    ))]
    UnexpectedStructure {
        type_name: &'static str,
        target_structure: &'static str,
        value: Box<plist::Value>,
    },
    #[snafu(display("Failed to load slots in inventory"))]
    LoadInventory { source: Box<ItemError> },
    #[snafu(display("Failed to save slots in inventory"))]
    SaveInventory { source: Box<ItemError> },
    #[snafu(display("Num slots mismatch: expected {expected}, got {got}"))]
    NumSlotsMismatch { expected: usize, got: usize },
    #[snafu(display("Failed to load {i}-th slot"))]
    LoadSlots { source: Box<ItemError>, i: usize },
    #[snafu(display("Failed to save {i}-th slot"))]
    SaveSlots { source: Box<ItemError>, i: usize },
    #[snafu(display("Failed to load {i}-th item in slot"))]
    LoadSlot { source: Box<ItemError>, i: usize },
    #[snafu(display("Failed to save {i}-th item in slot"))]
    SaveSlot { source: Box<ItemError>, i: usize },
}

type Result<T> = std::result::Result<T, ItemError>;

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    IntoStaticStr,
    TryFromPrimitive,
    Serialize_repr,
    Deserialize_repr,
    EnumIter,
)]
#[repr(u16)]
pub enum ItemType {
    #[default]
    Unknown = 0,
    Clothing = 1,
    DeprecatedDirtBlock = 2,
    Flint = 3,
    Stick = 4,
    DeprecatedWoodBlock = 5,
    FlintAxe = 6,
    FlintSpear = 7,
    FlintPickaxe = 8,
    DoubleTime = 9,
    DeprecatedWorkbench = 10,
    TimeCrystal = 11,
    Basket = 12,
    Ember = 13,
    Charcoal = 14,
    Campfire = 15,
    FlintSpade = 16,
    Torch = 17,
    DeprecatedSand = 18,
    Blockhead = 19,
    Food = 20,
    Apple = 21,
    Mango = 22,
    MapleSeed = 23,
    PricklyPear = 24,
    FlintMachete = 25,
    DeprecatedStoneWorkbench = 26,
    Pinecone = 27,
    Clay = 28,
    DodoMeat = 29,
    DodoFeather = 30,
    CopperOre = 31,
    IronOre = 32,
    StoneAxe = 33,
    StonePickaxe = 34,
    CopperIngot = 35,
    TinOre = 36,
    TinIngot = 37,
    BronzeIngot = 38,
    CopperSpear = 39,
    TinSpade = 40,
    CopperArrow = 41,
    CopperBowAndArrows = 42,
    BronzePickaxe = 43,
    String = 44,
    ClayJug = 45,
    Coconut = 46,
    OilLantern = 47,
    Oil = 48,
    BronzeMachete = 49,
    BronzeSword = 50,
    Coal = 51,
    Door = 52,
    Ladder = 53,
    FlaxSeed = 54,
    Flax = 55,
    IndianYellow = 56,
    RedOchre = 57,
    Window = 58,
    CookedDodoMeat = 59,
    Orange = 60,
    SunflowerSeed = 61,
    Corn = 62,
    Bed = 63,
    StoneSpade = 64,
    IronIngot = 65,
    IronPickaxe = 66,
    IronMachete = 67,
    IronSword = 68,
    Trapdoor = 69,
    IronAxe = 70,
    Carrot = 71,
    GoldIngot = 72,
    GoldNugget = 73,
    CarrotOnAStick = 74,
    Ruby = 75,
    Emerald = 76,
    Cherry = 77,
    CoffeeCherry = 78,
    GreenCoffeeBean = 79,
    Cup = 80,
    Coffee = 81,
    RoastedCoffeeBean = 82,
    Linen = 83,
    LinenPants = 84,
    LinenShirt = 85,
    Sapphire = 86,
    Amethyst = 87,
    Diamond = 88,
    GoldSpade = 89,
    GoldPickaxe = 90,
    DodoEgg = 91,
    SteelIngot = 92,
    SteelPickaxe = 93,
    AmethystPickaxe = 94,
    SapphirePickaxe = 95,
    EmeraldPickaxe = 96,
    RubyPickaxe = 97,
    DiamondPickaxe = 98,
    UltramarineBlue = 99,
    CarbonBlack = 100,
    MarbleWhite = 101,
    TinBucket = 102,
    Paint = 103,
    PaintStripper = 104,
    BucketOfWater = 105,
    Pigment = 106,
    RainbowPaintCap = 107,
    InvalidPigment = 108,
    EmeraldGreen = 109,
    TyrianPurple = 110,
    Boat = 111,
    Chilli = 112,
    RainbowLinenPants = 113,
    RainbowShirt = 114,
    LinenCap = 115,
    RainbowCap = 116,
    LinenBrimmedHat = 117,
    RainbowBrimmedHat = 118,
    CopperBlue = 119,
    Leather = 120,
    Fur = 121,
    LeatherJacket = 122,
    RainbowJacket = 123,
    LeatherBoots = 124,
    RainbowLeatherBoots = 125,
    FurCoat = 126,
    FurBoots = 127,
    RainbowCoat = 128,
    RainbowFurBoots = 129,
    LeatherPants = 130,
    RainbowLeatherPants = 131,
    Upgrade = 132,
    Camera = 133,
    Portal = 134,
    AmethystPortal = 135,
    SapphirePortal = 136,
    EmeraldPortal = 137,
    RubyPortal = 138,
    DiamondPortal = 139,
    SunriseHatOfFullness = 140,
    SunsetSkirtOfHappiness = 141,
    NorthPoleHatOfWarmth = 142,
    SouthPoleBootsOfSpeed = 143,
    Kelp = 144,
    AmethystChandelier = 145,
    SapphireChandelier = 146,
    EmeraldChandelier = 147,
    RubyChandelier = 148,
    DiamondChandelier = 149,
    SteelLantern = 150,
    RawFish = 151,
    CookedFish = 152,
    TinFoil = 153,
    TinFoilHat = 154,
    Worm = 155,
    FishingRod = 156,
    SharkJaw = 157,
    FishBucket = 158,
    SharkBucket = 159,
    Lime = 160,
    Shelf = 161,
    TeleportHere = 162,
    Sign = 163,
    IronDoor = 164,
    IronTrapdoor = 165,
    CopperCoin = 166,
    GoldCoin = 167,
    Shop = 168,
    SoftBed = 169,
    GoldenBed = 170,
    BedBlanket = 171,
    RainbowSoftBed = 172,
    RainbowGoldenBed = 173,
    BlackWindow = 174,
    Magnet = 175,
    CopperBoiler = 176,
    ElectronicMotor = 177,
    CopperWire = 178,
    SteamEngine = 179,
    IronPot = 180,
    FishCurry = 181,
    DodoStew = 182,
    IceTorch = 183,
    SiliconIngot = 184,
    SiliconCrystal = 185,
    SiliconWafer = 186,
    TinArmorLeggings = 187,
    TinChestPlate = 188,
    TinHelmet = 189,
    TinBoots = 190,
    IronArmorLeggings = 191,
    IronChestPlate = 192,
    IronHelmet = 193,
    IronBoots = 194,
    IceArmorLeggings = 195,
    IceChestPlate = 196,
    IceHelmet = 197,
    IceBoots = 198,
    Rail = 199,
    TrainStation = 200,
    PigIron = 201,
    CrushedLimestone = 202,
    TrainWheel = 203,
    RailHandcar = 204,
    SteamLocomotive = 205,
    FreightCar = 206,
    DisplayCabinet = 207,
    PassengerCar = 208,
    Crowbar = 209,
    TradePortal = 210,
    DeprecatedGoldChest = 211,
    LargeSquarePainting = 212,
    LargeLandscapePainting = 213,
    LargePortraitPainting = 214,
    MedSquarePainting = 215,
    MedLandscapePainting = 216,
    MedPortraitPainting = 217,
    SmallSquarePainting = 218,
    SmallLandscapePainting = 219,
    SmallPortraitPainting = 220,
    Easel = 221,
    StoneColumn = 222,
    LimestoneColumn = 223,
    MarbleColumn = 224,
    SandstoneColumn = 225,
    RedMarbleColumn = 226,
    LapisLazuliColumn = 227,
    BasaltColumn = 228,
    StoneStairs = 229,
    LimestoneStairs = 230,
    MarbleStairs = 231,
    SandstoneStairs = 232,
    RedMarbleStairs = 233,
    LapisLazuliStairs = 234,
    BasaltStairs = 235,
    CopperColumn = 236,
    TinColumn = 237,
    BronzeColumn = 238,
    IronColumn = 239,
    SteelColumn = 240,
    GoldColumn = 241,
    WoodColumn = 242,
    BrickColumn = 243,
    IceColumn = 244,
    CopperStairs = 245,
    TinStairs = 246,
    BronzeStairs = 247,
    IronStairs = 248,
    SteelStairs = 249,
    GoldStairs = 250,
    WoodStairs = 251,
    BrickStairs = 252,
    IceStairs = 253,
    SteelDownlight = 254,
    Poison = 255,
    PoisonArrow = 256,
    GoldBowAndPoisonArrows = 257,
    SteelUplight = 258,
    WorldCredit = 259,
    PlatiumCoin = 260,
    PlatiumNugget = 261,
    PlatiumIngot = 262,
    PlatiumStairs = 263,
    PlatiumColumn = 264,
    GlassStairs = 265,
    GlassColumn = 266,
    BlackGlassStairs = 267,
    BlackGlassColumn = 268,
    Fuel = 269,
    Refinery = 270,
    Epoxy = 271,
    RawResin = 272,
    CarbonFibers = 273,
    CarbonFiberSheet = 274,
    CarbonFiberWing = 275,
    JetpackChassis = 276,
    JetEngine = 277,
    Jetpack = 278,
    TitaniumOre = 279,
    TitaniumIngot = 280,
    TitaniumStairs = 281,
    TitaniumColumn = 282,
    CarbonFiberStairs = 283,
    CarbonFiberColumn = 284,
    TitaniumPickaxe = 285,
    TitaniumSword = 286,
    TitaniumLeggings = 287,
    TitaniumChestPlate = 288,
    TitaniumHelmet = 289,
    TitaniumBoots = 290,
    CarbonFiberLeggings = 291,
    CarbonFiberChestPlate = 292,
    CarbonFiberHelmet = 293,
    CarbonFiberBoots = 294,
    Vine = 295,
    TulipBulb = 296,
    TulipSeed = 297,
    Coins = 298,
    RandomOre = 299,
    ElectricSluice = 300,
    OwnershipSign = 301,
    Cage = 302,
    CagedDodo = 303,
    WoodenGate = 304,
    AmethystShard = 305,
    SapphireShard = 306,
    EmeraldShard = 307,
    RubyShard = 308,
    DiamondShard = 309,
    Wheat = 310,
    Flour = 311,
    Yeast = 312,
    Salt = 313,
    Dough = 314,
    Bread = 315,
    Tomato = 316,
    Pizza = 317,
    Flatbread = 318,
    Milk = 319,
    Mozzarella = 320,
    YakHorn = 321,
    Razor = 322,
    YakShavings = 323,
    CagedDonkey = 324,
    CagedYak = 325,
    CagedDropbear = 326,
    CagedScorpion = 327,
    RainbowCake = 328,
    RainbowEssence = 329,
    CagedUnicorn = 330,
    Mirror = 331,
    PlasterColumn = 332,
    PlasterStairs = 333,
    AmethystColumn = 334,
    SapphireColumn = 335,
    EmeraldColumn = 336,
    RubyColumn = 337,
    DiamondColumn = 338,
    AmethystStairs = 339,
    SapphireStairs = 340,
    EmeraldStairs = 341,
    RubyStairs = 342,
    DiamondStairs = 343,

    Stone = 1024,
    Kiln = 1025,
    Brick = 1026,
    Limestone = 1027,
    MinedLimestone = 1028,
    Marble = 1029,
    MinedMarble = 1030,
    Furnace = 1031,
    WoodworkBench = 1032,
    TaylorsBench = 1033,
    Press = 1034,
    Sandstone = 1035,
    MinedSandstone = 1036,
    RedMarble = 1037,
    MinedRedMarble = 1038,
    WovenFlaxMat = 1039,
    YellowFlaxMat = 1040,
    RedFlaxMat = 1041,
    Glass = 1042,
    Chest = 1043,
    DeprecatedFood = 1044,
    GoldBlock = 1045,
    DeprecatedMango = 1046,
    Rock = 1047,
    Dirt = 1048,
    Wood = 1049,
    WorkBench = 1050,
    Sand = 1051,
    ToolBench = 1052,
    LapisLazuli = 1053,
    MinedLapisLazuli = 1054,
    CraftBench = 1055,
    MixingBench = 1056,
    ReinforcedPlatform = 1057,
    DeprecatedStonePickaxe = 1058,
    DeprecatedCopperIngot = 1059,
    Ice = 1060,
    DyeBench = 1061,
    Compost = 1062,
    Basalt = 1063,
    MinedBasalt = 1064,
    Safe = 1065,
    CopperBlock = 1066,
    TinBlock = 1067,
    BronzeBlock = 1068,
    IronBlock = 1069,
    SteelBlock = 1070,
    MetalworkBench = 1071,
    GoldenChest = 1072,
    DeprecatedBronzeMachete = 1073,
    PortalChest = 1074,
    BlackSand = 1075,
    BlackGlass = 1076,
    SteamGenerator = 1077,
    ElectricKiln = 1078,
    ElectricFurnace = 1079,
    ElectricMetalworkBench = 1080,
    ElectricStove = 1081,
    SolarPanel = 1082,
    Flywheel = 1083,
    ArmorBench = 1084,
    TrainYard = 1085,
    BuildersBench = 1086,
    ElevatorShaft = 1087,
    ElectricElevatorMotor = 1088,
    PlatiumBlock = 1089,
    CarbonFiberBlock = 1090,
    TitaniumBlock = 1091,
    DeprecatedIronSword = 1092,
    ElectricPress = 1093,
    Gravel = 1094,
    CompostBin = 1095,
    EggExtractor = 1096,
    PizzaOven = 1097,
    AmethystBlock = 1098,
    SapphireBlock = 1099,
    EmeraldBlock = 1100,
    RubyBlock = 1101,
    DiamondBlock = 1102,
    Plaster = 1103,
    FeederChest = 1104,
    LuminousPlaster = 1105,
}

impl ItemType {
    pub fn to_idx(self) -> usize {
        let idx = self as u16;
        (if idx >= Self::Stone as u16 {
            idx - Self::Stone as u16 + 1 + Self::DiamondStairs as u16
        } else {
            idx
        }) as usize
    }

    pub fn from_idx(idx: usize) -> Result<Self> {
        let id = if idx > Self::DiamondStairs as usize {
            idx - Self::DiamondStairs as usize - 1 + Self::Stone as usize
        } else {
            idx
        } as u16;
        Self::try_from(id).context(InvalidItemTypeIdSnafu { id })
    }
}

/// Item as stored in dynamic world XML (DroppedItem, etc.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ItemXml {
    pub item_type: u16,
    pub data_a: u16,
    pub data_b: u16,

    #[serde(
        default,
        deserialize_with = "crate::util::serde::deserialize_some",
        serialize_with = "crate::util::serde::serialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub sub_items: Option<plist::Value>,

    #[serde(
        default,
        deserialize_with = "crate::util::serde::deserialize_some",
        serialize_with = "crate::util::serde::serialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub dynamic_object_save_dict: Option<plist::Value>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub type_id: u16,
    pub data_a: u16,
    pub data_b: u16,
    pub selected_sub_item_index: u8,
    pub padding: u8,
    pub sub_items: Option<Slots<{ Self::MAX_SUB_ITEMS }>>,
    pub dynamic_object: Option<AnyDynamicObject>,
}

impl Item {
    pub const MAX_SUB_ITEMS: usize = 4;

    fn from_sub_item_values(value: plist::Value) -> Result<Option<Slots<{ Self::MAX_SUB_ITEMS }>>> {
        let sub_item_values = match value {
            plist::Value::Array(values) => values,
            _ => UnexpectedStructureSnafu {
                type_name: "subItems",
                target_structure: "plist::Array",
                value,
            }
            .fail()?,
        };
        (!sub_item_values.is_empty())
            .then_some(
                Slots::from_values(sub_item_values)
                    .map_err(Box::new)
                    .context(LoadSubItemsSnafu),
            )
            .transpose()
    }

    fn to_sub_item_values(&self) -> Result<Option<plist::Value>> {
        Ok(match self.sub_items.as_ref() {
            Some(sub_items) => Some(plist::Value::Array(
                sub_items
                    .to_values()
                    .map_err(Box::new)
                    .context(SaveSubItemsSnafu)?,
            )),
            None => None,
        })
    }

    fn from_dyn_obj_save_dict(item_type_id: u16, value: plist::Value) -> Result<AnyDynamicObject> {
        let item_type = ItemType::try_from(item_type_id)
            .context(InvalidItemTypeIdSnafu { id: item_type_id })?;
        AnyDynamicObject::try_from_save_dict(item_type, value).context(LoadDynObjSaveDictSnafu)
    }

    fn to_dynamic_object_save_dict(&self) -> Result<Option<plist::Value>> {
        match self.dynamic_object.as_ref() {
            Some(dynamic_object) => Some(
                dynamic_object
                    .to_save_dict()
                    .context(SaveDynObjSaveDictSnafu),
            )
            .transpose(),
            None => Ok(None),
        }
    }

    fn try_from_bytes(data: Vec<u8>) -> Result<Self> {
        let bytes = data.as_slice();
        if bytes.len() < 8 {
            return ItemDataTooShortSnafu {
                got: bytes.len(),
                data,
            }
            .fail();
        }
        // SAFETY: from_le_bytes expects [u8; 2], we provide slice exactly that long
        let type_id = u16::from_le_bytes(bytes[0..2].try_into().unwrap());
        let data_a = u16::from_le_bytes(bytes[2..4].try_into().unwrap());
        let data_b = u16::from_le_bytes(bytes[4..6].try_into().unwrap());
        let selected_sub_item_index = bytes[6];
        let padding = bytes[7];

        // Pop first 8 bytes and avoid malloc
        let mut compressed_extra = data;
        compressed_extra.drain(0..8);

        let mut sub_items = None;
        let mut dynamic_object = None;
        if !compressed_extra.is_empty() {
            let extra_bytes = decompress(&compressed_extra).context(DecompressExtraBytesSnafu)?;
            let dict: plist::Dictionary =
                plist::from_reader_xml(extra_bytes.as_slice()).context(DeserializeExtraSnafu)?;
            if let Some(value) = dict.get("s") {
                sub_items = Self::from_sub_item_values(value.to_owned())?;
            }
            if let Some(value) = dict.get("d") {
                dynamic_object = Some(Self::from_dyn_obj_save_dict(type_id, value.to_owned())?);
            }
        }
        Ok(Self {
            type_id,
            data_a,
            data_b,
            selected_sub_item_index,
            padding,
            sub_items,
            dynamic_object,
        })
    }

    pub(crate) fn try_from_value(value: plist::Value) -> Result<Self> {
        match value {
            plist::Value::Data(item_data) => Item::try_from_bytes(item_data),
            _ => UnexpectedStructureSnafu {
                type_name: "Item",
                target_structure: "plist::Data",
                value,
            }
            .fail(),
        }
    }

    fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut buffer = Vec::with_capacity(8);

        buffer.extend_from_slice(&self.type_id.to_le_bytes());
        buffer.extend_from_slice(&self.data_a.to_le_bytes());
        buffer.extend_from_slice(&self.data_b.to_le_bytes());
        buffer.push(self.selected_sub_item_index);
        buffer.push(self.padding);

        let mut dict = plist::Dictionary::new();
        if let Some(sub_items) = self.sub_items.as_ref() {
            dict.insert(
                "s".to_string(),
                plist::Value::Array(
                    sub_items
                        .to_values()
                        .map_err(Box::new)
                        .context(SaveSubItemsSnafu)?,
                ),
            );
        }
        if let Some(obj) = self.dynamic_object.as_ref() {
            dict.insert(
                "d".to_string(),
                obj.to_save_dict().context(SaveDynObjSaveDictSnafu)?,
            );
        }

        let serialized_extra =
            to_xml_plist(&plist::Value::Dictionary(dict)).context(SerializeExtraSnafu)?;
        compress_into(&serialized_extra, &mut buffer).context(CompressExtraBytesSnafu)?;

        Ok(buffer)
    }

    pub(crate) fn to_value(&self) -> Result<plist::Value> {
        let bytes = self.to_bytes()?;
        Ok(plist::Value::Data(bytes))
    }
}

impl Item {
    pub fn item_type_raw(&self) -> u16 {
        self.type_id
    }

    pub fn item_type_raw_mut(&mut self) -> &mut u16 {
        &mut self.type_id
    }

    pub fn item_type(&self) -> Result<ItemType> {
        let raw = self.item_type_raw();
        ItemType::try_from(raw).context(InvalidItemTypeIdSnafu { id: raw })
    }

    pub fn set_item_type(&mut self, item_type: ItemType) {
        *self.item_type_raw_mut() = item_type as u16;
    }

    pub fn damage(&self) -> u16 {
        self.data_a
    }

    pub fn damage_mut(&mut self) -> &mut u16 {
        &mut self.data_a
    }

    pub fn color_raw(&self) -> u16 {
        self.data_b
    }

    pub fn color_raw_mut(&mut self) -> &mut u16 {
        &mut self.data_b
    }

    pub fn color(&self) -> Result<PigmentColors> {
        PigmentColors::decode_colors(self.data_b).context(DecodeColorSnafu { color: self.data_b })
    }

    pub fn set_color(&mut self, colors: PigmentColors) {
        *self.color_raw_mut() = colors.encode_colors();
    }

    pub fn new(item_type: ItemType) -> Self {
        Self {
            type_id: item_type as u16,
            data_a: 0,
            data_b: 0,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items: None,
            dynamic_object: None,
        }
    }

    pub(crate) fn from_xml(xml: ItemXml) -> Result<Self> {
        let mut sub_items = None;
        let mut dynamic_object = None;
        if let Some(sub_item_values) = xml.sub_items {
            sub_items = Self::from_sub_item_values(sub_item_values)?;
        }
        if let Some(dict) = xml.dynamic_object_save_dict {
            dynamic_object = Some(Self::from_dyn_obj_save_dict(xml.item_type, dict)?);
        }

        Ok(Self {
            type_id: xml.item_type,
            data_a: xml.data_a,
            data_b: xml.data_b,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items,
            dynamic_object,
        })
    }

    pub(crate) fn to_xml(&self) -> Result<ItemXml> {
        let sub_items = self.to_sub_item_values()?;
        let dynamic_object_save_dict = self.to_dynamic_object_save_dict()?;

        Ok(ItemXml {
            item_type: self.type_id,
            data_a: self.data_a,
            data_b: self.data_b,
            sub_items,
            dynamic_object_save_dict,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slot(pub Vec<Item>); // TODO consider switch to smallvec

impl Slot {
    pub fn new(items: Vec<Item>) -> Self {
        Self(items)
    }

    pub fn try_from_value(value: plist::Value) -> Result<Self> {
        match value {
            plist::Value::Array(values) => Ok(Self(
                values
                    .into_iter()
                    .enumerate()
                    .map(|(i, value)| {
                        Item::try_from_value(value)
                            .map_err(Box::new)
                            .context(LoadSlotSnafu { i })
                    })
                    .collect::<Result<Vec<Item>>>()?,
            )),
            _ => UnexpectedStructureSnafu {
                type_name: "Slot",
                target_structure: "plist::Array",
                value,
            }
            .fail(),
        }
    }

    pub fn to_value(&self) -> Result<plist::Value> {
        Ok(plist::Value::Array(
            self.0
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    item.to_value()
                        .map_err(Box::new)
                        .context(SaveSlotSnafu { i })
                })
                .collect::<Result<Vec<_>>>()?,
        ))
    }
}

impl Deref for Slot {
    type Target = Vec<Item>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Slot {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Slots<const N: usize>([Slot; N]);

impl<const N: usize> Default for Slots<N> {
    fn default() -> Self {
        Self(std::array::from_fn(|_| Slot::default()))
    }
}

impl<const N: usize> Slots<N> {
    pub fn new(slots: [Slot; N]) -> Self {
        Self(slots)
    }

    pub fn into_inner(self) -> [Slot; N] {
        self.0
    }

    pub fn from_values(values: Vec<plist::Value>) -> Result<Self> {
        if values.len() != N {
            return NumSlotsMismatchSnafu {
                expected: N,
                got: values.len(),
            }
            .fail();
        }
        let mut arr = core::array::from_fn(|_| Slot(Vec::new()));
        for (i, value) in values.into_iter().take(N).enumerate() {
            arr[i] = Slot::try_from_value(value)
                .map_err(Box::new)
                .context(LoadSlotsSnafu { i })?;
        }
        Ok(Self(arr))
    }

    pub fn to_values(&self) -> Result<Vec<plist::Value>> {
        let slot_values = self
            .0
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                slot.to_value()
                    .map_err(Box::new)
                    .context(SaveSlotsSnafu { i })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(slot_values)
    }
}

impl<const N: usize> Deref for Slots<N> {
    type Target = [Slot; N];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<const N: usize> DerefMut for Slots<N> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

// An inventory of a blockhead
#[derive(Debug, Clone, PartialEq)]
pub struct Inventory(Slots<{ Self::NUM_SLOTS }>);

impl Inventory {
    pub const NUM_SLOTS: usize = 8;

    pub fn new(slots: Slots<{ Self::NUM_SLOTS }>) -> Self {
        Self(slots)
    }

    pub fn try_from_value(value: plist::Value) -> Result<Self> {
        match value {
            plist::Value::Array(values) => Ok(Self(
                Slots::from_values(values)
                    .map_err(Box::new)
                    .context(LoadInventorySnafu)?,
            )),
            _ => UnexpectedStructureSnafu {
                type_name: "Inventory",
                target_structure: "plist::Array",
                value,
            }
            .fail(),
        }
    }

    pub fn to_value(&self) -> Result<plist::Value> {
        Ok(plist::Value::Array(
            self.0
                .to_values()
                .map_err(Box::new)
                .context(SaveInventorySnafu)?,
        ))
    }
}

impl Deref for Inventory {
    type Target = Slots<{ Self::NUM_SLOTS }>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Inventory {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl IntoIterator for Inventory {
    type Item = Slot;
    type IntoIter = std::array::IntoIter<Self::Item, { Self::NUM_SLOTS }>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.0.into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::dynamic_object::{
            AnyDynamicObject, DynamicObject, InteractionObject, InteractionObjectType, UniqueID,
            workbench::{Workbench, WorkbenchType},
        },
        Inventory, Item, ItemType, PigmentColor, PigmentColors, Slot, Slots,
    };
    use crate::util::plist::{diff_plist_keys, to_xml_plist};

    #[test]
    fn test_color_round_trip() {
        let mut item = Item {
            type_id: ItemType::Flint as u16,
            data_a: 0,
            data_b: 0,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items: None,
            dynamic_object: None,
        };

        let colors = PigmentColors {
            pigments: [
                PigmentColor::RedOchre,
                PigmentColor::EmeraldGreen,
                PigmentColor::UltraMarineBlue,
            ],
        };

        item.set_color(colors);
        let recovered = item.color().unwrap();
        assert_eq!(recovered, colors);
    }

    #[test]
    fn test_item_serialization_basic() {
        let items = vec![
            Item {
                type_id: ItemType::Flint as u16,
                data_a: 10,
                data_b: 20,
                selected_sub_item_index: 1,
                padding: 0,
                sub_items: None,
                dynamic_object: None,
            },
            Item {
                type_id: ItemType::SteelPickaxe as u16,
                data_a: 100,
                data_b: 0,
                selected_sub_item_index: 0,
                padding: 0,
                sub_items: None,
                dynamic_object: None,
            },
        ];

        for item in items {
            let serialized = item.to_value().unwrap();
            let deserialized = Item::try_from_value(serialized).unwrap();
            assert_eq!(item, deserialized);
        }
    }

    #[test]
    fn test_invalid_item_id() {
        let item = Item {
            type_id: 9999,
            data_a: 0,
            data_b: 0,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items: None,
            dynamic_object: None,
        };
        assert!(item.item_type().is_err());
    }

    #[test]
    fn test_extra_basket_isolation() {
        let item_in_basket = Item {
            type_id: ItemType::Apple as u16,
            data_a: 0,
            data_b: 0,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items: None,
            dynamic_object: None,
        };
        let mut basket_items = [const { Slot(vec![]) }; 4];
        basket_items[0] = Slot(vec![item_in_basket]);

        let item = Item {
            type_id: ItemType::Basket as u16,
            data_a: 0,
            data_b: 0,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items: Some(Slots(basket_items)),
            dynamic_object: None,
        };

        let serialized = item.to_value().unwrap();
        let deserialized = Item::try_from_value(serialized).unwrap();
        assert_eq!(item, deserialized);
    }

    #[test]
    fn test_slot_serialization() {
        let item = Item {
            type_id: ItemType::Flint as u16,
            data_a: 0,
            data_b: 0,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items: None,
            dynamic_object: None,
        };
        let slot = Slot(vec![item]);
        let serialized = slot.to_value().unwrap();
        let deserialized = Slot::try_from_value(serialized).unwrap();
        assert_eq!(slot, deserialized);
    }

    #[test]
    fn test_standard_chest_extra_deserialization() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
        <key>chestType</key>
        <integer>0</integer>
        <key>flipped</key>
        <false/>
        <key>floatPos</key>
        <array>
                <real>11191.5</real>
                <real>670</real>
        </array>
        <key>interactionObjectType</key>
        <integer>2</integer>
        <key>isInUse</key>
        <false/>
        <key>ownerID</key>
        <string>server</string>
        <key>paintColor</key>
        <integer>0</integer>
        <key>pos_x</key>
        <integer>11191</integer>
        <key>pos_y</key>
        <integer>670</integer>
        <key>saveItemSlots</key>
        <array>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
                <array/>
        </array>
        <key>saveTime</key>
        <real>5018.8335087001324</real>
        <key>uniqueID</key>
        <integer>5952</integer>
</dict>
</plist>";
        let dict = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let dyn_obj = AnyDynamicObject::try_from_save_dict(ItemType::Chest, dict).unwrap();
        assert!(matches!(dyn_obj, AnyDynamicObject::Chest(..)));
    }

    #[test]
    fn test_shelf_extra_deserialization() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
        <key>chestType</key>
        <integer>2</integer>
        <key>flipped</key>
        <false/>
        <key>floatPos</key>
        <array>
                <real>11191.5</real>
                <real>668</real>
        </array>
        <key>interactionObjectType</key>
        <integer>2</integer>
        <key>isInUse</key>
        <false/>
        <key>ownerID</key>
        <string>server</string>
        <key>paintColor</key>
        <integer>0</integer>
        <key>pos_x</key>
        <integer>11191</integer>
        <key>pos_y</key>
        <integer>668</integer>
        <key>saveItemSlots</key>
        <array>
                <array>
                        <data>
                        8wAAAAAAAAA=
                        </data>
                </array>
                <array>
                        <data>
                        +QAAAAAAAAA=
                        </data>
                </array>
                <array>
                        <data>
                        LgQAAAAAAAA=
                        </data>
                </array>
                <array/>
        </array>
        <key>saveTime</key>
        <real>5034.406163521111</real>
        <key>uniqueID</key>
        <integer>836</integer>
</dict>
</plist>";
        let dict = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let dyn_obj = AnyDynamicObject::try_from_save_dict(ItemType::Shelf, dict).unwrap();
        assert!(matches!(dyn_obj, AnyDynamicObject::Chest(..)));
    }

    #[test]
    fn test_portal_chest_extra_deserialization() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
        <key>chestType</key>
        <integer>4</integer>
        <key>flipped</key>
        <false/>
        <key>floatPos</key>
        <array>
                <real>11193.5</real>
                <real>668</real>
        </array>
        <key>interactionObjectType</key>
        <integer>2</integer>
        <key>isInUse</key>
        <false/>
        <key>ownerID</key>
        <string>server</string>
        <key>paintColor</key>
        <integer>0</integer>
        <key>pos_x</key>
        <integer>11193</integer>
        <key>pos_y</key>
        <integer>668</integer>
        <key>saveTime</key>
        <real>5061.7033485174179</real>
        <key>uniqueID</key>
        <integer>838</integer>
</dict>
</plist>";
        let dict = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let dyn_obj = AnyDynamicObject::try_from_save_dict(ItemType::PortalChest, dict).unwrap();
        assert!(matches!(dyn_obj, AnyDynamicObject::Chest(..)));
    }

    #[test]
    fn test_basket_with_bed_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
    <data>
        DAAAAAAAAZIfiwgAAAAAAAAH7Zlbc6JIFMefJ5/C9ZVKwBvolMlUcxMQuSio
        +IagaARBQNF8+gUzk93Z2kqfhzztwouN/s6F0/8+bRfDH9cobFw2abaPj8/N
        1hPVbGyOXuzvj8Fz07bEx37zx8vD8A9e5yzHEBpJuM/yhmGzqsw1mo8kiZIk
        3JAkb/ENQ5VnVqP0QZKC1mw0d3mefCfJoiie3Ip68uKoAjPSSONkk+Y3tXT2
        WBo8+bnfLMO8e/8tnfJbf+/lLw/fhofN7SUbktVHeeemqVsN/jb6NvTd3L2P
        jAK9X4q83RfBzxskva4Uf92VC1F2L4O5VzAnmxalURIJLa+ycyI5um3Z/Zw6
        izGRjfLRJWXJAcFaJKJL29yi+j2ixSzjRCLezGu+R4fKbuUfTUbc5VQXZc6r
        pLUO2ptg0Z2lZBy07cg3roS07ktCF0XzWxAsLMZIKrs2z645vnU7Biy3PQfr
        YvFGj3aJi2hJ2bcjR6LSK9udts+9lshlp/FCPKHKTggWnDdFp2M7uoYRXTi7
        xZpITjwR2/7SaSWJeo1QZ8Ayme2ITkZI7lmq7Po7dV9cxo5i37w9cqPIkVvc
        mNCoRci4YRCGki6POytRCKJ4kFBT0WJXlR2yTdk+d90FYpWLzPg+QefSYR2e
        3KTDLFfzgnj15lm80IKZErK9y+VyEyq7mWz3du0LP0jnu/FpuzKz8XZ3iriB
        6joepWuMJZs2Q3DJVKYNiuAoPXyt7Hz+tvEEmioMku/ZN4KhSWWSSmtf6mnh
        25FY7Zcr8/BqtZNpSB1Xna7hZPd6ElEvYBjL989tm8xEdn1UaMMb0YG+TYmw
        w+420YQ/9dNRnC/p5ZJEYlzZvQnhVEWTUiLPz3clkb+kNCQxSkPcAemTSmn/
        sPwdCpF21+SnkIm0AAtNkXbAQjowXB8SLsZCKiTxCdK6EMjDQbyEVHzioJxm
        kJxUSJ1uSBOwEIU0BwtdkYawUAdpNmSC8SpQkJZBSoAPp0AqrsOmRceXYAFI
        vJIKtgT8GKlYFVQQ3tMEAHEB5Ol2kLnbwDwBoO29iWHDAXKaQFaLCukqOkSZ
        oHAG0iiIJ3w4AxLOhIRTIcU0IP1pBiwmPhxoWiYQyAQmju8FGsQTaCubATsd
        HpIgJRAhKjC/bDfXgNMCWgigPg4qJj6nGeTpQHOnQXYpUE5zgJ7KvWUif03r
        Mb6sTibEE6iJ6RBlypDFCVot5aaIL2a53+H/ZAUQSAG2aPxCkP5dmbiDg2ai
        9+uzg8MH9FkONVRDNVRDNVRDNVRDNVRDNVRDNfRfh3BnTPmX3WdnzA/osxz+
        r9BfFf4YlT/e30gPyfv76peHPwEV755kRh8AAA==
    </data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");

        assert!(matches!(
            item.sub_items.expect("item must have sub_items")[0][0].dynamic_object,
            Some(AnyDynamicObject::Bed(_))
        ))
    }

    #[test]
    fn test_door_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
	<data>
		MAEAAAAAAAAfiwgAAAAAAAAHZZFfT8IwFMWf4VPUvrM7/gkxpUQZJiREljge
		fDJzu+LCWGtbHPv2doMxdE+99/R3T09bNj8dUvKDSicim9G+41KCWSTiJNvN
		6DZ47k3pnHfZnbdZBG/+ksg00Yb426f1akFoD+BRyhQBvMAj/nr1GhDrAbB8
		oYR+GSMfAPI8d8KSciJxKEENvhISlSnW1qxnB5zYxNQec3b/E8eqcRIZ3u2w
		PRY8ZlAutruoZ/kjFdEer5sdlmQGd6i4y6Aua/YzFaHxhW7gUKmwqjpMYZjy
		/nAyGjtjBlXX6OPBfaMxuI5VtonBQ1BIbGcYuqN2CpFnqFZeQ2uj7KNzjcre
		n8GlrXEp9PupbV0lbZuXdNGmq/z/2WOWfB/xNklNTPsTd3A7wOD86M1afRjv
		/gIIHASpRwIAAA==
	</data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(
            item.dynamic_object,
            Some(AnyDynamicObject::Door(_))
        ));
    }

    #[test]
    fn test_ladder_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
	<data>
    	NQAAAAAAAAAfiwgAAAAAAAAHbZFNb8IwDIbP8Cuy3Kn5UAFNIWijTKqEtkqU
    	w05TRT0WrTRZElb675cWurLBKfabx29sh82P+4x8ozZC5jM68PqUYL6Vqch3
    	M7qJn3pTOudddhe8LOLXaElUJowl0eZxFS4I7QE8KJUhQBAHJFqF65g4D4Dl
    	MyX0w1p1D1AUhZdUlLeV+wo0EGmpUNty5cx6rsBLbUrdMyf3P+04NRVby7sd
    	9oklTxlUh8vO6kl+z2RiI2ma2w5LtE7qqMM0JhkfjCbjseczqLNW9weTVmPw
    	W1bbCov7uFTY2orc4g4190cMmrihZZGjDoMWNla7PXKD2o3E4Jw2uEqcwUJm
    	Ul/b96/dlTRvx2uynus2Xd5ou5r2P3vIxdcBLxtviOFkOL3kGZy23p71j/Hu
    	D8Y1j35IAgAA
	</data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(
            item.dynamic_object,
            Some(AnyDynamicObject::Ladder(_))
        ))
    }

    #[test]
    fn test_egg_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
	<data>
    	WwAAAAEAAAAfiwgAAAAAAAAHbVHLbsIwEDzDV7i+E8d5EKhMUEuohITaSA2H
    	nqo02ULUkKS2ef09jmkIj568O56dmbXZeL/O0Ra4yMpihKlhYgRFUqZZsRzh
    	RfTSG+Cx32UPwdsk+ginqMozIVG4eJ7PJgj3CHmqqhwICaIAhfPZe4SUBiHT
    	V4zwSsrqkZDdbmfENctIynVNFCTkZQVcHuZKrKcGjFSmWNmc1K/iKDTNEul3
    	O+wHDn7KSH2o7g89wd95GcuwFM1th8Wcx7rqMA5x7lPb8yzDZUR3Le5awxZj
    	5DymZZdQgAiUUavb2J4IXxzgHElhWSFhCdynjDSllr0Ku4plsoqyNfBWVifo
    	O0PDNN0+dS3bsb2LsHquKsXnvh05e9WbXfs17MM9W+97yxXxFupAN3kcyzbV
    	m1Hq0cFdmk2R/W5gFvxj4bi2eWnS7N+e+qP97hHkeAN2fwIAAA==
	</data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(
            item.dynamic_object,
            Some(AnyDynamicObject::Egg(_))
        ))
    }

    #[test]
    fn test_train_station_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
	<data>
		yAAAAAAAAAAfiwgAAAAAAAAHdVJNc4IwED3rr0i5SwRHkU7EsWo7zjiVGfHQ
		UyeF1dIiSZP4wb9vABVa2lOyb9/u230JGZ/3CTqCkDFLR4Zldg0EaciiON2N
		jE3w2BkaY69N7marafDizxFPYqmQv3lYLqbI6GA84TwBjGfBDPnLxTpAugfG
		82cDGe9K8XuMT6eTSXOWGbJ9TpTYF4yDUNlSN+voAjNSkaFlyu4/xtFoFIfK
		a7fIJ2ReRHB+6OiClvA2iTmHW7JFtjSRgGt5RpXPZEWgQtDi1iICaOJZPcfp
		m32Ci6jC+5ZTYQTfyoq2capA0FDpaVdvHxCqIONQaeTpHQhvQPD1equUi3Qj
		4d+B2SkFsZhVeamEfhNPgtD2EHwJr3ROtcCUJUw01btNdc7k67nJLDz4m501
		2YUzv7mSHiGI97XFSndtd+i4pms7fWtgubZd8zQnKjirxq5Pk3Vj0UMafx2g
		bsx1ArvnDAZufSKCyz9SncX/8trfx6a6mvYCAAA=
	</data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(
            item.dynamic_object,
            Some(AnyDynamicObject::TrainStation(_))
        ))
    }

    #[test]
    fn test_sign_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
    <data>
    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
    4jj6w3k/Ro/J52flG/z86Pz26T/fSrj+CwsAAA==
    </data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(item.item_type(), Ok(ItemType::Basket)));
        assert!(matches!(
            item.sub_items.unwrap()[3][0].dynamic_object,
            Some(AnyDynamicObject::Sign(_))
        ));
    }

    #[test]
    fn test_caged_dropbear_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
    <data>
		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
		Bj7/1b99+gfrUG4lQhAAAA==
    </data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(item.item_type(), Ok(ItemType::Basket)));
        assert!(matches!(
            item.sub_items.unwrap()[1][0].dynamic_object,
            Some(AnyDynamicObject::DropBear(_))
        ));
    }

    #[test]
    fn test_caged_scorpion_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
    <data>
        DAAAAAAAAgwfiwgAAAAAAAAHdZNZj6M4FEafu35FJq9RldlDRqlqQYAsQMIa
		IG8sgUAgZt9+fYd090jTmvGLP9v3XFuyzvp7n6Wz9lpWMXx8ztEPZD67PnwY
		xI/oc24awjs9//71tv6LO20MR+FneRpX9UwxWWm/mc3fAWDyPL0CwBncTJH2
		ujF79gCAP85n81td538D0HXdhztVffgwmworoJQwv5b1ID2bvT+Bj6AO5s9r
		fnb/13Oeu0Hs119v39b36/BVrcE0PVduWbpT+JXAf8YpfVsHbu2+ktbxzM/R
		hXEX/crMLrlogUdWnbB32wwFbMOAbOhXcrqF94krNLW28q1rN31BQ9GDbLn3
		RD8HOJFF4RbVvGaoLmB8tCGB7VVlN97xicPzTLXODz8jyDTrnDLILFcI6yWN
		2cvTJszUUZWUAQuFum0HHxL0vSsmbo9nh+OiERyfYBe7Pe1HHuOXFXKvcOpq
		1ZBTWQtHRk7Z3FDAjMzCHrCJc3n00oxiq6p33dSoi3k8b2MaRaODVaBHLS8b
		yJ1wiI62U2Q1JnjUIE4ccuPMCJDFuQBSIAM38WpVlmHCrVJss1kaQgvzLV8t
		pU1lYqOsue4QTFydaSJN7GIu1M8pqqb5tY/ESF+NLHxID40eEF5t6mRU1G55
		7hDGDrRx4jbtkrfBWXmwgTykAtkr7uGmYTbLXQbCTVSGNHuHNhN9IRdkYzdL
		n4UTt4hVix0u55xS+NgR2OQUhePQplUZKq5nQp2kLBITPdIcZGDHDakf5YlT
		jmAnwYNhjOXCw4URA/vbHqpRufcZNkgESMe+ePNAsKiLRe5pzZXWX/+nEh57
		IXYRwi+llhdGuzmmSAnTnlkdFk1b9AxiDyglnSwloe45bq3aiaOKZlsMKU2F
		mJOGeoAGy915LJkkQ1l3q8SGTNpusMCp2llVBrtp70d64uIt3tqd+FCrjLDa
		jSxYxWrJGS66cpzLSVylFF/2PW0xnavUMqUaheVNnIkhqEYEtFgewsPKe2Cd
		eqJDHaX0oKJxOyEdXx9tgtN1DVZXf5Lg82UG+K3GGvzh0x/mIOpvWbr/Jf9J
		z8OXsmvwEvrr7Qe4ouQuZwQAAA==
    </data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(item.item_type(), Ok(ItemType::Basket)));
        assert!(matches!(
            item.sub_items.unwrap()[2][0].dynamic_object,
            Some(AnyDynamicObject::Scorpion(_))
        ));
    }

    #[test]
    fn test_caged_unicorn_deserialization() {
        let xml = "
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
    <data>
		DAAAAAAAAQwfiwgAAAAAAAAH7ZhJj5tIGIbP6V/h8RV1l/GCceTuCLAxNBiD
		wRi4YfZ9Nduvj/EknZlRlh4pl9HAhQ++53kpQSGVav2picJRZeWFl8TPY/hp
		Mh5ZsZGYXuw8j08S+YiOP708rP/YHAhJ5bejNPSKcsSfcJYmRuNHALA0DS0A
		NtJmxLO0KI1uGQBsufFo7JZl+hGAuq6f9J56MpKoBwvA50lq5WXL3sIeb8KT
		WZrj22P+TP/bcG53Tc8oXx4+rAOrfSnWoD/drvQ81/viL9WHtamX+r1SHezL
		UT/fO+Braw1+borO9qtpe/VbDGVrHHuB6JqkFWUhm0FRmDwaEac0TbHeY9qd
		y5is0OjNjopp9qRN5mpTJiCeSDRx2qZesYQhY8n7puK7S8uA4qL3hNdyT9rG
		9Wgc4YT0Uo6ozitoyaJRoF4d0NB8MrW1eWG3qBXLr1HjZ2zvhVMBijr/uj3s
		bU0M8DkUtojXRQW8YlNwwSB+FyNL56KjVbU7gJnVCnrvkXKWVvhWrzgiw3fT
		3DpPpjm2O01Lscy7CFFQMc2m0bSoKIeNsw0TzP3emxEdDCMhwtIFXGLmLBBU
		V4UWkhswtiGxbY0SLMpQOlKtMoc/7jX6TPYeZ3kqKngzCNZ1r+qISprE8OpV
		ydSjyVD7M4HMSFUxmaMYcIyVBQdTXvUeFQviPACFzl7lwsF9y50hfMUda4z1
		ApEIcg54x9TZJpRHcEwgZrJW9d6u2aTFYlHUnNcFK/lS49Z+WSGq3JLcAm4Z
		PWNOEneGzjt1gZBzD4kPu95zfNKvuKXhkZJfLjFX0JqmCdgrLNaX00lLfbQl
		XUuadrvlPpFJECo83XtXySRmqVt3jge6MMhQyF5B2WWDMotKX0lyaSf1JF+e
		PXwy8ZQMP6bivvd4W7QFOTvaq4ATLCEqxGkh6tlrxxB1AQWa7oIDc6QSxbDa
		CQSHVtw19++Qa+QqQlnFNHkWbxZ26YZnIKJUuljwvIMBnBNDatJP4n8582+v
		9gf/zHehf8YP0AAN0AD9z6ANhTHBL5NwDKPfA23fA+3fAwm/J2nzO8f0vaRf
		rsewt/XYj+O/QT8ZwwAN0AAN0AAN0AAN0H8T+rZeeqtuzfsW2RrcN9BeHj4D
		pJmqx9cTAAA=
    </data>
</plist>";
        let data: plist::Data = plist::from_reader_xml(xml.as_bytes()).unwrap();
        let bytes: Vec<u8> = data.into();

        let item = Item::try_from_bytes(bytes).expect("should parse");
        assert!(matches!(item.item_type(), Ok(ItemType::Basket)));
        assert!(matches!(
            item.sub_items.unwrap()[1][0].dynamic_object,
            Some(AnyDynamicObject::Donkey(_))
        ));
    }

    fn inventory_round_trip(inventory_data: &[u8]) {
        let inventory_value =
            plist::from_reader_xml(inventory_data).expect("should be able to deserialize");
        let inventory =
            Inventory::try_from_value(inventory_value).expect("should be able to parse");
        let round_trip_inventory_data = to_xml_plist(
            &inventory
                .to_value()
                .expect("inventory should be converted to value"),
        )
        .expect("should serialize");
        let round_trip_inventory_value =
            plist::from_reader_xml(inventory_data).expect("should deserialize");
        let round_trip_inventory =
            Inventory::try_from_value(round_trip_inventory_value).expect("should parse");
        assert_eq!(inventory, round_trip_inventory);

        let inventory_value: plist::Value =
            plist::from_reader_xml(inventory_data).expect("should deserialize");
        let round_trip_inventory_value: plist::Value =
            plist::from_reader_xml(round_trip_inventory_data.as_slice())
                .expect("should deserialize");
        let mut diffs = Vec::new();
        diff_plist_keys(
            "",
            &inventory_value,
            &round_trip_inventory_value,
            &mut diffs,
        );
        assert!(
            diffs.is_empty(),
            "structural fidelity violations:\n{}",
            diffs.join("\n")
        );
    }

    #[test]
    fn inventory_round_trip_test() {
        let inventory_data = b"
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<array>
        <array>
                <data>
                AQAAAAAAAAw=
                </data>
        </array>
        <array>
                <data>
                DAAAAAAAAgwfiwgAAAAAAAAH7dyxbtNQFAbguX0K4z25sCHkpApNQZUiSNV0
                gM2KrWCRJpZtYfL22KmaFAGpGBiQPi/3v77fOb7rWZxcfL9fR9/yqi62m1H8
                avgyjvLNcpsVm9Uovlu8G7yOL8bnyYvpx8vFp/lVVK6Luonmd29n15dRPAhh
                UpbrPITpYhrNZ9e3i6jrEcLVhziKvzRN+SaEtm2Haa+Gy+19D+swr7ZlXjW7
                Wdds0BUMsyaLu888dP/pOt3brFg24/Oz5Gu+G9dJ6Jdul1ZV2ocn6SzJ0ibd
                p9nqZvLwtKP9STgc/Q5NIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiC
                IAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiC
                IAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAiCIAj6S5SEtKrS3T4e0pPK
                z6vHwvbP7Y/oxB0gCIIgCIIgCIL+X/Ts7NTuq25/nZ2eq3x/8zivnZi6jujE
                7SEIgiAIgiAIgiAIgiAIgiAIgiAIgiAIgiAIgiAIgiAIgiAIgiAIgiAIgiAI
                giAIgiAIgiAI+ufo+GOhQ+oOi2XTr+W6qLvwA2esHopJ5wAA
                </data>
        </array>
        <array>
                <data>
                DAAAAAAAAgwfiwgAAAAAAAAH7ZZLk6JIFEbXXb/CcWtUJYKITljVwdMSBAFB
                gR2SKCgvIXn++gZ7pucRHRPR2wlzw5fccy65uUGuvjZxNKr8vAjT5H08fcPG
                Iz/xUhgml/exaQivi/HXj5fVb9yONWyVH2VRWKCRajLbDTsavwJAZ1nkA8AZ
                3EjdbvbGqO8BAK+MR+MAoex3AOq6fnMH6s1L4wEsgJqnmZ+jdts3e+2FN4jg
                uP/M9+7/OE7/FoYe+nj5srr57UexAsOj37l57g7hb+nLCrrIfaSjxtH8he5X
                /f6ogD9LK/DfplP3Ekvrv27ytUZ/X/U5rC9/ZPqTcgL9RBY1L/vnGwYYn17s
                XChcNpGGDR4UMGzKSAd112SLgo1OGwbiLaEgcsKIChuHsCkTQztYOVedKxtC
                yuUHD1QnUSNn2XIWtgIDjQM8r++pJLEyzG5md3DOAelIadIhbjITiF0dA2bw
                YlNqo08+OorUfEHG4fXC1Kx302iBSiWbB1WdHgrNo53Gv6eIrI3r7OGZohsx
                IZJCgvEvWs0LjMJPvNSKZwRPh0Rc7HNW2RZgf4P2rDPCLmEuj3Nim1ykHGap
                Sx06mY3e+ZuFxQiYbC8LZcemta47eMt1FsNZuJdt9kE5ePixtGVNm58vDXkR
                bluNzwJVz21B/pQxe4IK13SUe5DkEJsluYav8dYavClER/dA295ZQFG3nKRx
                oNaZCgNBxrekLVMmZkf1MfTmYCpjpMA0+Hrw7mwYc/BkcOb8wnIct3adPbmX
                7LMFbNEvXJWfVLCM5/Jt6TAl0BNJXQyeVKiLyfFOaEuhadd8t1RwoSTm8VWb
                YF1yXkOTcohkg0RZxQgRNXw8dQcv+hQDv6TQbnPDExP5+G3nddJBcZAx7Q4w
                kQ6xnCQlSGStKVFYqkEbDx45pXZ7xwBuu7VIh6LOXSiibBHnVRH5Z6ut1Paq
                EV45OVWG1xEE6uuDZxPxqdrpJj1LGuNyrWrZykoLcPBwNMRalETd511I6Zqe
                NvrVK8ylnAxeeTXx672+Yt2GWt8agQisjNKJ+zxUTpynzlyO2su8FiKXMqsY
                KW2QTAaPiatMXxZ3vp+oX5sk+8fw/HsGfwrRT+gJPaEn9ISe0P8ZWvwc+ut3
                +iP1xceteQUed+qPl29sHDTy6gsAAA==
                </data>
        </array>
        <array>
                <data>
                DAAAAAAAAAwfiwgAYA9lXgL/7dlBT4MwFAfw8/gUtXd4ejOmsGxjJkuIw8gO
                89ZBo0QGpDTWfXsLmqkXx8nD/HPh0ffrn97eoWL6tq/Yq9Jd2dQhvwouOVN1
                3hRl/RTyTXbrX/Np5ImLeL3ItumStVXZGZZu5slqwbhPNGvbShHFWczSZPWQ
                MZdBtLzjjD8b094QWWsD2asgb/Y97CjVTau0OSQuzHcbgsIU3P3mI/3Hcdxq
                UeYm8ibiRR2iTlD/cl9Sa9kX36qJKKSRQ7W7n30+Nhw6dGwBAQEBAQH9AyTo
                90m5HhMPBAQEBAR0tujUpNzaEfFAQEBAQEBni05NyscxgxgICAgICOjv0Nfo
                OlauOdwwChruHyPvHUCTe1QWHQAA
                </data>
        </array>
        <array>
                <data>
                DAAAAAAAAAwfiwgAAAAAAAAH7d3JjqNWFAbgdfdTON5aXRiXx8hVLcxswGAb
                PO3MjBnNaNfTx1R3p5Moqt5FivSzuQf4/stdcAS7O/96i6NO7eRFkCYvXfKp
                3+04iZXaQeK9dA2d+zLtfn39PP+NUWn9qLGdLAqKsqMZC1mkO90vBEFlWeQQ
                BKMzHU0Wt3rnMQdBsKtup+uXZfY7QTRN83Ru1ZOVxi0sCC1PMycv7/Jjsi+P
                wJNd2t3HY77N/rflPK7agVW+fv40D537azEn2uFxds7zc1v8pfo0t8/l+b3i
                vTX17WjcoPG+15Rw2enmpUwbViCdOpBX6rNAu+ey2MV9qs3R66TcBFI6jlZR
                6AnWyjzlKvnWq8OhxzdXf8pvEqsyldhRb4TtzvwoM9tcKGbNLF5OLnFpNgvJ
                YfPTuHDcW8XEzWGo8sTgMBSKI5GO2EjihHNQmW6by0bausgK0d2oNBXKjMP7
                XH8aFqXXCOur8jyYyId9WtW0Sg7Uxk0k2vXbXHy7pwa9HVFSqBl9bb+iIvUa
                aWbExHfirgkbTt2OJeY2EghKNPxZRBNxmxvf1jO/ZvfsMD1w7NFgA3K5rrf+
                hpmMfD46euubJYwOpnLhN44Ur5Klwb6v05AcZTeIthbVtxYDfee8SRG93ygL
                JY6UU0gRYi/xRV+UyGbbb3aprBFtTlAr8dpcqczSuUmhZ/ZpYnu2WjoscTOv
                Nrnzylnmk5kyXlyCzarM5Xve5qzj826gLupzdEsMf0Tn9YbJfDPlt1src7Le
                ePM2jZcKR7JvsX6KRyGnyW1uMqzdky8H3nCR3+0xeZLE2JQm3vKicdua8EL/
                lLiBYFiziqnL1WySJLM2V5b1dZZcGXrWN8rKdaL8YJJv8vCS8hZDV4VSaMou
                ZenK6q/UZLC3RHbV5taWl0VNzw56zJWcTPhLcp+OS5aMxt6xCquiiarUmpq5
                nVzV4qzXTjXYt7kBwVYXjl8fSFtc3u8cH7OkvN8qhJJ4z5Kgyfltnz337ELV
                7scB75TC4X2d0krvF9k0CiNtnAySft8VblfbDIbr9Ow2HL+/7Ht6Yzxe9ZeX
                944gfrTEnPi4Y5QfPUI1/0j+K6KAgICAgICAgICA/gOE31ggICAgICAgICAg
                ICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAg
                ICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAg
                ICAgICAgICAgICAgICAgICAgICAgICCg/yn61Yb12pr9Hvxgw/qf6IM1AAEB
                AQEB/Qr9/Cr9WT1uBlbZjlkUFI/iD75cbuYdlAAA
                </data>
        </array>
        <array>
                <data>
                DAAAAAAAAAwfiwgAYA9lXgL/nVBNC8IwDD27X1F736I3kW6jbgrC0InzoLey
                Fh3uo3TF6r+3myh6ETGXvOTlvYSQ8FqV6CJUWzS1j8feCCNR5w0v6qOPd9nC
                neAwcMgwXkfZPp0jWRatRululiwjhF0AKmUpAOIsRmmy3GbIegDMVxjhk9Zy
                CmCM8Vg35eVN1Q22kKpGCqVviTVzrcDjmmO75uH+cY7t8iLXgTMgZ3ELWgJd
                shVTinXgDQ0IZ5r16GCojdmRUuP3DDwpAj8pN/8qqflb+XXnC1myfwiB/l2B
                cwc3T8VwxQEAAA==
                </data>
        </array>
        <array>
                <data>
                DAAAAAAAAwwfiwgAYA9lXgL/nZBRC4IwFIWf81esveutt4hpmBYEUkL2UG/D
                jZJMxxyt/n1Xo6iXCAdjZzv3O3dcNrtdSnKVuinqyqdjb0SJrPJaFNXRp7ts
                6U7oLHDYMN5E2T5dEFUWjSHpbp6sIkJdgFCpUgLEWUzSZLXNCGYALNaU0JMx
                agpgrfV4W+Xl9aUtbCDVtZLa3BMMcxHwhBEU2zzTv76Dr6LITeAM2Fneg4ZB
                e+CNa81b8aEGTHDDO3WwIa4It/U7B14Wg3/IeX/S9iXD4y/yrdDsBsKgG1fg
                PABFr9BBxQEAAA==
                </data>
        </array>
        <array>
                <data>
                DAAAAAAAAAwfiwgAYA9lXgL/7dlBT4MwFAfw8/gUtXd4ejOmsOCYyRLiSGQH
                d0PaTCKDpjTivr0FzdSL42jmnwuPvl//9PYOFfO3fc1elemqtgn5VXDJmWrK
                VlbNLuSb/M6/5vPIExfJepE/Zkum66qzLNvcpqsF4z5RrHWtiJI8YVm6esiZ
                yyBa3nPGn63VN0R93wfFoIKy3Q+wo8y0Whl7SF2Y7zYE0krufvOR/uM4blVW
                pY28mXhRh6gTNLzcV2FMMRTfqpmQhS3GSvbx59OHY4eOLSAgICAgoH+ABP0+
                KZ92E+KBgICAgIDOFp2alOt4QjwQEBAQENDZolOTcjslHggICAgI6I+hr/l2
                rFxzvIYUNF5SRt47sNC68TsdAAA=
                </data>
        </array>
</array>
</plist>";
        inventory_round_trip(inventory_data);
    }

    #[test]
    fn real_inventory_bronze_age_round_trip_test() {
        let inventory_data = b"
        <?xml version=\"1.0\" encoding=\"UTF-8\"?>
        <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
        <plist version=\"1.0\">
        <array>
                <array>
                        <data>
                        AQAAAAAAAJI=
                        </data>
                </array>
                <array>
                        <data>
                        DAAAAAAAAZIfiwgAAAAAAAAH7Zlbc6JIFMefJ5/C9ZVKwBvolMlUcxMQuSio
                        +IagaARBQNF8+gUzk93Z2kqfhzztwouN/s6F0/8+bRfDH9cobFw2abaPj8/N
                        1hPVbGyOXuzvj8Fz07bEx37zx8vD8A9e5yzHEBpJuM/yhmGzqsw1mo8kiZIk
                        3JAkb/ENQ5VnVqP0QZKC1mw0d3mefCfJoiie3Ip68uKoAjPSSONkk+Y3tXT2
                        WBo8+bnfLMO8e/8tnfJbf+/lLw/fhofN7SUbktVHeeemqVsN/jb6NvTd3L2P
                        jAK9X4q83RfBzxskva4Uf92VC1F2L4O5VzAnmxalURIJLa+ycyI5um3Z/Zw6
                        izGRjfLRJWXJAcFaJKJL29yi+j2ixSzjRCLezGu+R4fKbuUfTUbc5VQXZc6r
                        pLUO2ptg0Z2lZBy07cg3roS07ktCF0XzWxAsLMZIKrs2z645vnU7Biy3PQfr
                        YvFGj3aJi2hJ2bcjR6LSK9udts+9lshlp/FCPKHKTggWnDdFp2M7uoYRXTi7
                        xZpITjwR2/7SaSWJeo1QZ8Ayme2ITkZI7lmq7Po7dV9cxo5i37w9cqPIkVvc
                        mNCoRci4YRCGki6POytRCKJ4kFBT0WJXlR2yTdk+d90FYpWLzPg+QefSYR2e
                        3KTDLFfzgnj15lm80IKZErK9y+VyEyq7mWz3du0LP0jnu/FpuzKz8XZ3iriB
                        6joepWuMJZs2Q3DJVKYNiuAoPXyt7Hz+tvEEmioMku/ZN4KhSWWSSmtf6mnh
                        25FY7Zcr8/BqtZNpSB1Xna7hZPd6ElEvYBjL989tm8xEdn1UaMMb0YG+TYmw
                        w+420YQ/9dNRnC/p5ZJEYlzZvQnhVEWTUiLPz3clkb+kNCQxSkPcAemTSmn/
                        sPwdCpF21+SnkIm0AAtNkXbAQjowXB8SLsZCKiTxCdK6EMjDQbyEVHzioJxm
                        kJxUSJ1uSBOwEIU0BwtdkYawUAdpNmSC8SpQkJZBSoAPp0AqrsOmRceXYAFI
                        vJIKtgT8GKlYFVQQ3tMEAHEB5Ol2kLnbwDwBoO29iWHDAXKaQFaLCukqOkSZ
                        oHAG0iiIJ3w4AxLOhIRTIcU0IP1pBiwmPhxoWiYQyAQmju8FGsQTaCubATsd
                        HpIgJRAhKjC/bDfXgNMCWgigPg4qJj6nGeTpQHOnQXYpUE5zgJ7KvWUif03r
                        Mb6sTibEE6iJ6RBlypDFCVot5aaIL2a53+H/ZAUQSAG2aPxCkP5dmbiDg2ai
                        9+uzg8MH9FkONVRDNVRDNVRDNVRDNVRDNVRDNfRfh3BnTPmX3WdnzA/osxz+
                        r9BfFf4YlT/e30gPyfv76peHPwEV755kRh8AAA==
                        </data>
                </array>
                <array>
                        <data>
                        DAAAAAAAAJIfiwgAAAAAAAAH7ZXBT4MwFMbP46+ovcPTmzGFpcLUKlGI7LBj
                        QxskMmhKY91/b2HRuGhc4mmH9tLv9f2+rz31keX7tkNvUo/t0Mf4IjrHSPb1
                        INq+ifG6ugkv8TIJyFn2lFabYoVU144GFevrnKUIhwBUqU4CZFWGipw9V8hl
                        AKweMcIvxqgrAGttxCcqqoftBI5Q6EFJbXa5CwudIRJGYHfNPv3gOe5UtLVJ
                        ggV5lbtkJDBtruJa80l8UwsiuOGzYmVK70pK6T2L5w58tgj87Sxp1tw2/3Hm
                        lu7XD+dvEKUe8pCHPOShE4COfe4PNqXsyED5Uq45zywC80RLgg87lbwFaAcA
                        AA==
                        </data>
                </array>
                <array>
                        <data>
                        DAAAAAAAApIfiwgAAAAAAAAH7dlPa4MwFADwc/spstzr62CHMlLLW/+Ao3GW
                        2UOPotLaWhXN5vrtFx0rGwwjO5bnxaf55eXxyCVEzD7OKXuPyyrJsym/t8ac
                        xVmYR0m2n/KtvxpN+MweirvFy9zfeUtWpEmlmLd9WjtzxkcAWBRpDLDwF8xb
                        O68+0zkAli5n/KBU8QhQ17UVNMoK83MDK/DKvIhLdVnrZCM9wYpUxPUyX9l/
                        laP/Rkmo7OFAnOKLXQloXvorKMugCX5EAxEFKmgjxA22z7MzbUfgOvQHQiRE
                        iBAhQoQIESJEiNANIgHdB4fVZn5AWXUfHDTKUD5016BRinJiRPs+mfZtTWZk
                        Xi5B1zGiEuXWiN5QboyoQLnrg0IjOvUpXLegNqIjyrERHfp0/NQHHdH9z050
                        v7dw1068oq4aCBEiRIgQIUKECBEiRIjQrSM6Y5r6co30YHvPLKC9hbaHnx7/
                        tIkcHwAA
                        </data>
                </array>
                <array>
                        <data>
                        DAAAAAAAA5IfiwgAAAAAAAAH7dhNa4MwGAfwc/spslxLzQZj60ZqeaqWWnSz
                        zB56FJVO+qJomOu3X3TFdTCSMHrYIF6M5pfHv9GASCfv+x16S8sqyw9jfGNc
                        Y5Qe4jzJDpsxXoWz4QhPzD69sp+tcB04qNhlFUPBauq5FsJDQqAodikhdmij
                        wHNfQsRrEOI8YYRfGSseCanr2ogaZcT5voEVCcq8SEt29HixIR9gJCzB/DKf
                        1b/F4WeTLGZmv0e36dGsKGl2/Cgqy6hpnLV6NIlY1LbCpQ3gLwEW7rjtIV3X
                        ObIewBsB30TIdsAHKbLAX0kRz+RK0Uyxkn+RTHwKFNBABd2Dv5Wiu/axyDPF
                        KlOwUQl+oUwj8NfSTHMVNFN5CxyFu2uQI0WLnytRIl5COUwH4LriJZSDZcP8
                        VpyBI4B5/YsMUzhtogwdEmXQSCONNNJII4000kijP4hkH8TO8jRO9EHcIVEG
                        jf4Z+no1uhbvbP+NUNL+OTH7Hy3t4NzQEQAA
                        </data>
                </array>
                <array>
                        <data>
                        DAAAAAAAA5IfiwgAAAAAAAAH7dhBb4IwFADg8/wVjLtWM5eYBTFv1jlGEdww
                        2Y6MMiQqECBj/vsVTNyWGF+zk4dysdqP1ye0zUuNydduq31GRZlk6Vgf9Pq6
                        FqVhxpM0Husr/6E70idmx7im7tR/82Zavk3KSvNW98yaanqXEMjzbUQI9anm
                        MevF10QMQmYLXdPXVZXfEVLXdS9oVC/Mdg0siVdkeVRUeyaCdcUNPV5xXQxz
                        iP4nHfErT8LK7FwZm2hvlgZpPsS3oCiCpvGrdWXwoAra1qKGw/Vkjdsecuw6
                        gQAUUkghhRRSSCGFLgMZBKlyYnoDboZUOTEdglsiOcT0FtxaBmUo6oPbR9Ec
                        GJ6TAyxEkS0TiQPDXkNMQxn0AfZQBo1QtAEbf+I7YI5EJInEU5nh1sBmKHqX
                        GU4qEpfJKZKJJBYCPlUegeEz05ZBA5klFck8pwRsfDguM+lE4jgSK3jzj61m
                        vlwetqhzW80RnctBIYUUUkghhRS6NITWATV9BidE6oCaLsGJkRxq+goOUvoI
                        RMG1UDQF91SV/PNvji3R2Z4nG6Q9bTY73+flnIYEFwAA
                        </data>
                </array>
                <array>
                        <data>
                        DAAAAAAAA5IfiwgAAAAAAAAHvVHRboIwFH2Wr+j6Dte9LUuBdOASFlTM8MHH
                        hjaODKEpzdC/t60x2bKpxIf1pefee87paS6J97sGfQnV110b4sdgipFoq47X
                        7TbE6/LVf8Jx5JGHdJmUm2KGZFP3GhXrlzxLEPYBqJSNAEjLFBV59l4i4wEw
                        W2CEP7SWzwDDMATMsoKq21liD4XqpFD6kBsz3wgCrjk2z5zcf8QxXV5XOvIm
                        5FMcop6AvUzFlGIWfEMTwplmDs1XCXXnLQvdBM4jAteVYkUvKP8iUXoP6WYG
                        OiYDHZPhH0i/fgN2P+em4bn9EXDbjbwjbCEt8HQCAAA=
                        </data>
                </array>
                <array>
                        <data>
                        DAAAAAAAAJIfiwgAAAAAAAAHjU/BDoIwDD3LV8zdoXozZkAmqMGgYsSDx4Ut
                        SERYxiL69w6MRi/GXvra1/faEv92KdFVqKaoKxePnRFGospqXlS5iw/pwp5g
                        37PIMNwG6TGZI1kWjUbJYRZHAcI2AJWyFABhGqIkjvYpMh4A8w1G+KS1nAK0
                        beuwbsrJ6ks32ECiaimUvsfGzDYCh2uOzZqn+9c5psuLTHvWgJzF3WsIdMlU
                        TCnWgQ80IJxp1qN1TumMmlhFbs/AiyLwW7mkO0r/U8I3fPNG0p9MoH/Isx72
                        38H+ZwEAAA==
                        </data>
                </array>
        </array>
        </plist>";
        inventory_round_trip(inventory_data);
    }

    #[test]
    fn test_inventory_dyn_obj_round_trip_0() {
        // Contains: GoldenBed, CagedYak, CagedDonkey, CagedDodo, SharkBucket, FishBucket
        let inventory_data = b"
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<array>
	<array>
		<data>
		AQAAAAAAAAwfiwgAAAAAAAAHjY9Pa4QwEMXP+imyuetsb6VEJVULLtIVVik9
		BhNct/4JMWzqt290aWkPK80lL/Pm/TJDos++Q1ehpnYcAvzg7zESQz3ydmgC
		XJUv3iOOQpfskmNcvhcpkl07aVRUz3kWI+wBUCk7AZCUCSry7FQiywBIXzHC
		Z63lE4AxxmdLl1+P/dI4QaFGKZSecwvzbMDnmmP7zY3+Zxxb5W2tQ9chH2IO
		JwLLZV9MKbaIX8ohnGm2qkOTNtRQe0ywOvBtEdhOZubfSbgLuTTxG6XbkB9l
		zXVDAuv+ofsFGE6eVJYBAAA=
		</data>
	</array>
	<array>
		<data>
		DAAAAAAAAgwfiwgAAAAAAAAH7ZhJc5swFIDPya9wfWViGZtg3HGSYTFLjDEY
		eePGZnZMAFvgX1/jTJK206bTHnpCF5543/ekGb2LNHmqkrhzcvMiOKQPXbzX
		73bc1D44Qeo9dFeQv6O6T4+3ky/cgoU7ddrJ4qAoO+qKkSW2070DgM6y2AWA
		g1xHlSUddi41AJgq3U7XL8vsKwAIoZ7ZUD37kDRgAdT8kLl5WcuXYncXoeeU
		TveyzGv1H7Zz+esEdvl4ezOJ3PqxmIDmc5mZeW42wXfRzcQxS/MaidpUoBF9
		GejhmgFvqQn43JS9Kf06fjZ/CdH/Av1pDy/em4j2AXqfiKHx7EBijnjJPJU4
		xgwljLVRpVSkbDUefN4VYbQcEMY2I4RqI5h4OaYEUFK05jz7BG6M4P2oGp8H
		aYXJSzmk51Lj6euInPtDWfFwSaos6HBFvcb48HxWxb3v7KHhQord7ARY+ys/
		ZchkWjVeWvkJR/Kjs6/QJpMtwg1d7RGh5DtRG82j/plzY4zB2QpTl1IYx8tN
		vW08r5J4L51qs7g8FAZxLARpnYAXc3UaiKIxUEwTUpbnAG1hicJiI4fFyGi8
		eT4QFrJN7bQI8o7IKPwGMa5oCfzWeklYuJoTfl5Giq7rXhVG4Sxh68ZjDp6W
		KT5e0KyOSaPQnRE4mgUSmZ9zJZV2e8NeF3mkaPosHuDH47Dm9cbb2ZbfTznQ
		D9k1NdRiYgW49Vw4bm1klCeohkEiYZaeZMtn0pOJ6cF21cbrw6Swp2QfqVha
		38eUaq2IerXfwMTdOpwoDUkUMSjM8pJPsGVw3OHj6/mV6Sl0PcUxEOZU/im6
		58g4HZYHJUaZC3DLGAcUO1Nrc7zOKX04HvnO6OrBei9r86bR/rLT4o9O+30j
		f0CfdHsLtVALtVALtVALtVALtVALtdD/hj5uPO/RJXl9QpiA6wPD4+03hQT/
		HfcQAAA=
		</data>
	</array>
	<array>
		<data>
		DAAAAAAAAQwfiwgAAAAAAAAH7Zg9b4MwEIbn8Ctc73DpVlWGyHxURaItqGTo
		iAClKAQQWKX59zWOmjRVSxiYops4fM+998r2cmarz11JPvK2K+rKpLfGkpK8
		SuusqDYmXccP+h1dWRq7cV+c+C30SFMWnSDh2g58h1AdgDdNmQO4sUvCwH+N
		idQA8J4poe9CNPcAfd8byUAZab0bwA7Ctm7yVuwDKabLAiMTGZVtDupnduRq
		VqTC0hZsm++tjsHwkX9J2yZD8CNasCwRiYq2nNuce5zz3lQZOKbOIOcA8VHI
		nhN6mkfJm9gumgL583hypih5Ez3NtOPuFE/u38fCYPyShZHqP37JTtCIB4QQ
		QgghhBBCCCGEEEIIoSuHLg1YUf9d+HvAulT5uPlvNDtVHiOZVE8MDNQDhKV9
		AWbLibMXEQAA
		</data>
	</array>
	<array>
		<data>
		DAAAAAAAAQwfiwgAAAAAAAAHjZRtb4IwEMdf66fo+l6q25KZpWJu4EQpD4uQ
		xb1jQpD4AAE25rdfwcTNhHC+4uj9ev3fXa98+nPYk+8oL5L0OKEjZUhJdNyk
		YXKMJ9T3XgdjOlX7/E53NG/tzki2T4qSuP6LWGiEDhiDLNtHjOmeTlyxWHlE
		xmBsZlNCt2WZPTNWVZUS1JSySQ81WDA3T7MoL09CBhvIDUpYhlQec45+JUeu
		hsmmVPs9votOasFZ/ZF/QZ4HtfHP6vEwKIPGsmPdgOUYAKpJ42EX1xXkghlL
		CLog7QHMYQvEWbeGeaVvwfG7NUgoOUMdGiQUg/2IQskNkPYE9gKF8vaUr497
		BweHAnBnt0BvKPQBDl6C8JZIPpgVWoIUhIVCXyDWKHQPFtpgLQILFV5Hwhuc
		gyhQaAcCufiyTgUs8QYbINqyw6bDjg3rXLzOCZ2PwEyxCTVWYLaljGn4bG4B
		tGj423mxpLN5iDhrnim1/wtRtlDPPQUAAA==
		</data>
	</array>
	<array>
		<data>
		DAAAAAAAAgwfiwgAAAAAAAAHtZXJsqNGEEXX7q94fluiGxAChON1O5hBYpQA
		ATtmMc9i+HqDPIftcHhhNlwgT1ZSdbPq48e5LN6eUdendfX1Hf4Cvb9FVVCH
		aZV8fTcN7vPp/cdvnz6+Z1TacDT2rSnSfnjTTEoS6bf3zyBINk0RgSBjMG+a
		JN6Mty0HCLLK+9v7YxiaH0BwmqYv3h71JajLPbAHta5uom5YpC3Z5w34Eg7h
		+zbMz9n/VM72NkyD4dun7z7yaPnWf4D7bXvyus7bxR/Udx+hN3gvddVZ8udr
		itMp+UWTQmYpoY/2EyfAY5zYmXZNffxY3DLvZu2cmJsdNGZMlTpPhHTMBK0G
		RT6AAkoubM5YVbmOWhROeMeGWrfYhtAzL04fIiR6OrJgKu0D0dKyATscyA1o
		iONjcj+6MXxaOqI05la5jTnUXOydi6TB9eL6Vt8JeNXpR+h393xEyitWw3yS
		EPEQwJoVtWDd6ZitL57YLzsXdnOfXMUiGYIEFio/pSE/afjG4AkggHmwDxWz
		P1yqurfCSKTWQrzXO2e77TMD2sLQYl0BUJp0r9xBCJgJ5MJyTaPsmBt1iwcs
		cpQSfkm4853eOc3JRIbjQdxlXekOmgB+JB7+cTEKm0Z1utQHaoTxJz1KJlxq
		ZT2uHrBzcp0B0A1brienzQUREm1ePFplidr58SRm3cjrkAMdJdklLg5Tqnjc
		RTunnu/B8kiTqBZ7rY9kfDqikDq7nXDRvYLCGnOix5Q/YyslxKavXU6ou3Nz
		Tlj3Rp+GzmCb/CQfi5TCTExtI0ENzJURSE5qUwbAV2WAXAIPyrnfuXzzBhkI
		Rim3tGB6ci1XFmPOsk+GmX90jQCsuvjejuNMGcmCYBprITsHH25ysU3lIeX4
		LFslIln9c4wGXd3eq8mZmPjhcDag9lylZTyNwZj7ms9QKN2JaAmszGYOY4di
		ePTUZtCXi8FfbfwB/ovLyX9wuasoPiZPrOhrq0ckYxDzVL2sdXGVdg7K22ud
		IremDggrPE6GRSpueai8GCXEK+BTl/PBwH1hxdd1LVIVJ9AXh/kLpdT31i8O
		tKZElNcKS1100ZiD62PhEBw9UyCPLOoZB9cRC+8Pn3+t5lAYajOqgh2JJwfA
		ipqZXQad+6GCYGJuFIYGQCDH8L7zgOzJlyfoxaWuS9Pw/VDLvGtlVj2iEOz0
		cklG5iFE+yUCTUmFIEianQMfrmyHU8rOnR7bzyEydtXCR+8Y2Wweej1I8m1Y
		krwO3NYN8iMToqsDnoTpoFfr5bJzSy/eQlXiACkh8i6vpZMO6haQs5lroIku
		dYE1hivF0bTJPm6aGsvdeedGr2cm9kLTvABcNJJWS/GkZpEKnqphwQ5FJ9OO
		MSoMXiksJmarURfhL+vgcBcKS5g1bApxsIsgOeUBYdf8fMZYW9SRJF2uhNaC
		6vNq+L0lvrrfQofWbm7JeERFlA3qbbfWTQ1o220TuLcX4UmiDp08mxgnwhtC
		PCRef3X/UZyxlRyZtXv4A+eXgA/HHrjVadfDM0KM1dMO95sW1Zpt9tfbnF4k
		feeIQ5ZTCK5lD7toJgSmcG9MO6IrWWwkVJpDMTR9aoTeIDbCuxpFzc985zy1
		z/67q7mEY8lyijdXf/1vJPVrB/yF/Nsg8n8L+r3Q39T28XWOfYCvU+7bp58A
		RN08h3wHAAA=
		</data>
	</array>
	<array>
		<data>
		DAAAAAAAAwwfiwgAAAAAAAAH3ZVbj6JIFMefpz+F6yvpLkBA2Ng9KbmpXCwU
		FX0DuQgiIBdBP/2As5PsJJumsw/7sPVSpyq//zknJ//kTL43l3hw8/IiTJP3
		IfGGDwdeckzdMAnehxtTemWH3z9eJn8IS97cI3GQxWFRDtBmqs75wfAVAJhl
		sQeAYAoDpM7X5qDNAYCoDwfDU1lmfwJQ1/Wb3VFvx/TSgQVAeZp5eXlX22Sv
		reDNLd1hW+Zn9t/aaX/d8Fh+vHybnL37RzEB3dW+7Dy3u+Bv0beJa5f2M1Jr
		Ef48tR/WwV8xnEVb3XXoopZmROUHVoTMvXyhsMUmJc+dLl4vJIVT05qmLipX
		X65w/yDJi+0TbHA/qFBajhbcbUO3Z5w3OPAlk+90XuDFayLxydqgy8Ai1qdD
		fHOYkQWUxN4FYLFA1B00dHwD2uxKyLGe7TsduakYS6sLj8qbktmvAiSyCXE7
		HG9iVBKpHk0xQNI2p9kOHd6kqsSXbKczGHmbC9egyS5rYR0+rPEhxGkb8jHa
		O4ergGU7V4+vG4XWtXE1H5G8K3W6SK1itCKj02Pq11gSqrEDV96cNvZBypn1
		zjNk9bhi2dpi82C50BS5EDqdTfALEUMmlxqFN9vFvoEYJTRGF3eVaJKncOMq
		WuDKfMaIqsZ6lMlenvUM/265meDysSwQKWKycpXc5d2JwdeV/FB5f+Ya9NzJ
		JWWKBaHqZrhSdbpR5MCQPBIkBcnDWLLUyAwUWmHG2iiwbgJnitnqLpFu3OzS
		dF35p+LUdLo5nvOhoKBKQ8sSNIBdPc7CHG51WsA4OmA4kfBPkiLPNDcRjXOI
		mjvX6ULRuVoNiLZoJDbVmeFmTDu3I9XIOSZkZBzYCKa1GJ49TD57S0ReVlSn
		c52ld3Qw0vXjhKduNDndxjFzCH0UUPTYAq6WnMWxZpG4pk5bAz5dCn7ZdAI+
		d7ECJcGony5+/135jxD8DBJxHf5/oS+N4L+eE6Eb/xrqswaCggPV4+fWaCEL
		qvPPe0CQx+AS74XucCn2QUILGb2QAxe9mfgzVPp7SqDCfgXq7Ymvodqf6QGV
		ohcafWFOfAT1fS/kQa2/nAW1/sYdqFFfMRnoNuuvz5Z7bt4JeO7lj5cf3FPW
		8i4IAAA=
		</data>
	</array>
	<array>
		<data>
		DAAAAAAAAgwfiwgAAAAAAAAHjZXZsptGEIav7adQdEv5sC9KHTuFEPsiVglx
		xw4SmxD700fIcRK74oq5oWf4v+4G/pl5/2Mqi80Qt4+8rj5v4Tdou4mrsI7y
		Kv28dWzuE7X948vH998OR8a+6OymKfJHt9GdvSIym+0nEKSbpohB8GAfNroi
		WvbmmQMEWW272WZd1/wOguM4vvmr6i2sy1X4APW2buK2m5Vnsk9P4C3qou2z
		zNfs37XznI3ysPvy8cP7LZ6/PN7B9fYc+W3rr8G/og/vkd/5r6ga6b+uMcnH
		9NtAuJ40LSDUkTuM6IAphVAuixcc8xM7WCtnNXyuRIplQFQboJnm0HAZ+FED
		DjCjXy+SyXG69qAWCvHjMFnGs1G1K0fjRu+58MCOScB1hnL2bJjqcGD2QH4R
		cNEceJRI1FtCQXHr+A5SXL1XveWe2NZEXjVGbzKehg5Wcu4Kapf36DlFWKEC
		/aKF5mYojxDvL6GbCysXZv5M1LTvOTVSqxOC1nftjEl2qUo9AiwnBZgh2JfC
		kjchjgQPWl7kKwczaAcTPKGAaiHQYH9JT6Ekzrjd58tNEoyJYIOJz1w9UwBZ
		POQmU3x9P6gzmAtphm7Hcu1MOAq1T8yjVULLncXTdnJjMp17JvFCTOPNPSbG
		6us/tDeCpsXwGBlXYdAi64omRyxhnw2EQwf7+f4OkblTCTXqEzKuWKzVr5x3
		2k2VoTg2zNwQ2Ban5CHHOv+Q8sHA7zY81Q4fsZyFz3pbGT1QOWmzckxbNhQp
		MrCtnhx1lyl0fdkFQrCgbuoCWrYHY5qzYyMZKuQ4GJ2LHNFXn6bLZ0pqMgHt
		drF+3537GzhAOKmcyfnMg4cWiupUmydvKIXdHicGAF+5Qr8fhTFQJxPzXInM
		4BCmR4zvCFAZ+DKw5elGcR23uIvgD0Rr91Vvrtwcp0mWQRY1p+zTl59f7gW/
		2fcd/B93pz91dxTgj5ET4D5J3aseXCQB86WnSW6vbi2Jk3dKPeJYqZD4y91d
		d3SShUpnT6K5C+SWQLcsVxR1rx0AMDm3cjsDlzlSJroJZgO6v3exyXVBibqg
		XPnnFJQkHZsBCa8GUBXusM9pzWXlEKcnzg+si7F26sj6nOps7sJXzx9u1w6u
		teseABHc32l+AOQDBwxQ/Fg5g+Bh5dCnU1NamnW1W+4++U5HowJD2q5mDKRi
		m1U5aY/qplTEQerZaeXIJkDIKd1l2o230wh9GGLJNhEx6zEjyzLLdrEH2EKP
		zQkfjC694PNrVagtvS88+lKRl0rik6JIRo2Qe2PhTauiOFWOguHaXsIJ5KiI
		F0qeppiVi0vWAAk18oSIOckHuGYtAcgM00pVtGZxMZtOfelg+3uepL6nyr1L
		Bq/V1Ou632JcEOJyC031yIW3KCovY1Cky2mSx/gMzPXDglXGEsazCNyw1/dc
		nPSSeRipdu6sA6pp0gF9ywoRRDteSO7nlqha0drdB7xQLIch8kUQV+4EDTsC
		OYZ3HHSPHCAEj6BO6ubQ8sEACTf/LEtHThZHpl10pDQvcXCMX7tMsENOCVft
		qYFDONtxG005LSygS+iCXAHS00X3iFUPfYR+xcXgTw1tpweeVqjV0D8k+V5k
		0fIq+rHS9yLzV0Q6rYr/Ifqn57+j58PXAfQOvo6nLx//BHhx38c1BwAA
		</data>
	</array>
	<array>
		<data>
		DAAAAAAAAwwfiwgAAAAAAAAHlZJNa4NAEIbP8Vds965jDqUfrIaJH0WiVqk5
		9CgqqcSo6NKt/76rgZBC0PS07+488+7LMGzzc6rId9H1ZVMbdK3plBR11uRl
		fTDoPnHVZ7oxFfZgv1vJZ+SQtip7TqL91vcsQlUAbNuqALATm0S+95EQ6QHg
		hJTQL87bVwAhhJaOlJY1pxHsIeqatuj44EszVTZoOc+p/Obs/ieOfM3LjJvK
		ih2LwewZjIe8pV2XjuJKrVie8nRSu9i1Y4ExojCmClxK15CjhzhCuAht74Fw
		AXLtQCxCdzk56zC+BTGYn4t7sJ4w0HF2LhJ6xOA4n0FCL2enf2cQ1oBefyPD
		Uucb2jvcNbOdFyWL0+IwmNbKVH4BwoIVou0CAAA=
		</data>
	</array>
</array>
</plist>";
        inventory_round_trip(inventory_data);
    }

    #[test]
    fn test_inventory_torch_round_trip() {
        // Contains OilLantern with Torch data in dynamic object save dict
        let inventory_data = b"
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<array>
    <array>
        <data>
        AQAAAAAAAJk=
        </data>
    </array>
    <array>
        <data>
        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
        </data>
    </array>
    <array>
        <data>
        DAAAAAAAApkfiwgAAAAAAAAH7ZVbj5pAFMefdz8F9ZWsIwpeGteGiwiKgAIi
        vCEXQUBu43L59AWb3bbpZps+Ntl5mTNz/r9zJpN/ZubfqjhCXty8CJLrcw/r
        D3qIe7UTJ7ien3uayj5Ne98Wj/MvjESrhrxE0igoICJrlMDTSO8JADJNIxcA
        RmUQWeAVFWlrALAUe0jPhzD9CkBZln2rU/XtJO6EBZDzJHVzWAttsacW6DvQ
        6bVtflT/7TjtrhPYcPH4MA/delHMQTe1KyvPrS74JXqYOxa07tG23JH3sQ6f
        7xnwlnpHRJKfok/RH6I5+NhkxzNNLt812d9IvWwpyuhILyjPr/0588AJp4Iv
        l0zDHCYBaqDS8ryJttrylnScz6uWQg65a5YMhpqghRtFcj1sxlm2Ly/HE4kY
        O7F5ZGeCLw72RBi7qtlxFCMrVRnUGx5VT8yIylA6qgCnTYyEmwwHuif7zWGz
        X2cmDdwIv5nny6jjNtwgC/xdMtvxMmq/sC5OD6js2Bzwptxn1yB0BAbXGDoI
        9cBji72C5kLHvZB0qoYFxOBWWLNGhV0sDI00+2Kb61SsbnvQkLUxYHMjcwFc
        WiCcNB2nyRExPFXDPe1HlpBJIUXHQi5yYuBKycrMbN0j9bDZTYlsf9S2q9Ry
        xft9wtEKBuZUMahmzQ+i2OAxRXRraoWNk9Ht4PhSZlHbUCdomCdhiTOm33Ge
        PbbPquZOIcvquXgkpOO1OGAps61SbISL6EiVxbPn2QUsGUw/x0057Di8MS+V
        JGxvxbCuCcHjlHrq4rIfs3BGzDYX6YRCIpOdiT/L6KM39kqe7LjWYv/olNur
        OT56yN5EH/n8/xL9vJe3qE3ef4I5uP8Ti8fv9QBKRr4GAAA=
        </data>
    </array>
    <array>
        <data>
        DAAAAAAAA5kfiwgAAAAAAAAHrZhPb9pAEMXP4VO4vsOmUg9RZYi2/GkA29gB
        pKQ3gg02NrYFVmm+fReQokZFzO8AFxb78fbNm9nZtZ3HP9vc+h3v9mlZtO2v
        rXvbiotlGaXFum3PZ4Pmg/3YaThfepPu7DXoW1We7msrmP9wh13LbiqlqyqP
        lerNelbgDqczy3Ao1fdty07quvqu1OFwaC2OqNay3B6BexXsyire1e+uIWua
        P7SiOrLNNGf2T3LM1Shd1p3GnZPF7529o45f5tdit1scB/+M7pxoUS9Oo0HY
        jbXvaT3K2qc76uPWJ9BK+6E2n6ugVPtLAnoVQSvCtNH+XASdo5M1rUXQWnvf
        wHTegwiKtK8J04FY0BdBifb2txFuQPe38WlD0pKRKshJPSWEaUU0memGgMmT
        02J8koW/EaZf2pOjW5LpEMgIl8s3ZVUAQCvieArriaw70OkiIjxjTKAyESgh
        TSwmPRM5/kZaTwwX5412BNQw1kR4DqeTzUxI0SWEKYULQQbl0AKZyQjPRFBJ
        to2U7HcV6XQ5aWIFYSrJzmlA8rozoFIEbYkFCTFzS4RvifACRkcOfp5cKhmJ
        bgMtQFUg+1QQ4ahUMlIFBYmuIEwpsSAmwhNiwZqAVqSe1vDESvY7wJQTM1FX
        yaBwZKa8pKgFcj1lRFN0uT856voz5svpFKSvP2O+hL29F17aKSX6QHeftX+4
        Tn8GCVk+gwSzDMjVE2FLNyDvpOkW0wWEaap9ofIMyNe+cGw1oJ/iOdKAxkST
        RzSNxBPEWZOcuyEBjYnjTyS6EdQkTzckaRlCM2VNTyTBLknLQPvCS4OzJln4
        GDLJ0YXE8SlxHK3gADLJoIBY8EzSgjShhhESUADrCZkp5w51FZ9oCokmF0aH
        EiznDjGhPh4S4ROiaXK5Mv/bmJUZflw0uNP7aEed3lZ3Gn8BZX8emUQXAAA=
        </data>
    </array>
    <array>
        <data>
        DAAAAAAAApkfiwgAAAAAAAAHrZdLU8IwFIXX8itq9xCdceE4BSY8HFHKQ2EB
        u9qmIW1oO21H9N8bqqKMyD06siHQL+ee5t7cNk77ea2tJ5EXKk2a9nnjzLZE
        4qeBSmTTns+u65d2u1VzTnvj7mwx6VuZVkVpTead4aBr2XXGeJZpwVhv1rMm
        w8HDzDIajPVHtmWvyjK7Ymyz2TS8LdXw0/UWLNgkTzORly9DI1Y3ExpBGdgm
        zJv6nh3zb6D8slU7cWLx0ioctv0yv7w897aDL6MTJ/BKrxrd8Y4cTznnt3Gz
        usI+Ljns+Mx7/v75NnMP6smxrLBfyl9Pu5q78XF5Ay25WxyQ34e8SomAVtxN
        EUgikEtCkrs+AtFKJtyUhHxkCULQ+ICEBHf7JKQQyEfCrRAo4O4cCUenxSgt
        EE8bJBytJJGigzxBRacQ49DdoUr0DjbrdEZCEQI9IlUQIr0gRNKyRPadj+zg
        EFFaIkpLxHjER/TmNBAdLubuBVAqI2SbA55CzBMQzijR7VAg4RJkCSKk6DRS
        4wqB1kgVKMRTBD5baE8GugQ63ejQG8UfSgXqTwrJHdQwIuTuFFhPtJJGalwj
        Nb5CwqVIWhQSbo0YV0iCzd0hr2tAOCh3EsmdxHIHNQwgHJTgGMmdRlZcIkoJ
        tuKAcf1vD2oIEiBEv2QJpPXEhxsrdXa6qaqCHz877aBjHn6GPj3sRuZidQJ1
        WHU+bdVeARjTcSE2DwAA
        </data>
    </array>
    <array>
        <data>
        DAAAAAAAApkfiwgAAAAAAAAH7ZXBjoIwEIbP8hTd3mHW28YUDIquGrKLEQ8e
        G9ooEaEpjaxvvwUj7mZXPBqT9tK/nW+mM3PokOHXIUNHLsu0yF3cd14x4nlS
        sDTfungdT+03PPQs8hJ8juNNNEEiS0uFovUonI8RtgF8ITIOEMQBisL5KkY6
        BsDkAyO8U0oMAKqqcmhNOUlxqMESIlkILtUp1MFs7eAwxbB+5hz9Vzr6lqWJ
        8qwe2fOTVxKoN32iUtJa/FA9wqiijZpV/nkt9m5jgdb0D+T7j4UIdFczuvh1
        VdNCXTk8F/SnL3CzRe/L5f0WtVBXOgYykIEMZKA70PV3bpU2NsOaQDPKPesb
        ackTWWEIAAA=
        </data>
    </array>
    <array>
        <data>
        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
        Lz/+A3l8mlrWDgAA
        </data>
    </array>
    <array>
        <data>
        DAAAAAAAAJkfiwgAAAAAAAAHdY67DsIwDEVn+hUhe2vYEEqLCgEJVEEFZWCM
        mgiqvqI0IvD3JOUlBiYf+9rXl8xudYWuQnVF24R4HIwwEk3e8qI5h/iYrfwJ
        nkUeGdLdIjulSySrotMoPc6T9QJhHyCWshIANKMoTdaHDFkPgOUWI3zRWk4B
        jDEBc1tB3tZusYNUtVIofU+smW8PAq45tm+e7j9x7JQXuY68ASnFPeoIuGI7
        phRz8CL4oqMB4UyznvZnaqiJ43hThr0Cb4nAfxOHH92e9BkI9Akj7wEqWgjS
        OAEAAA==
        </data>
    </array>
</array>
</plist>";
        inventory_round_trip(inventory_data);
    }

    #[test]
    fn test_extra_workbench_isolation() {
        let wb_data = Workbench::new(
            InteractionObject::new(
                DynamicObject {
                    float_pos: [0.0f32.try_into().unwrap(), 0.0f32.try_into().unwrap()],
                    pos_x: 5,
                    pos_y: 5,
                    unique_id: UniqueID::new(456),
                    owner_id: Some("wb_owner".to_string()),
                },
                InteractionObjectType::Workbench,
                false,
                false,
                PigmentColors::default(),
                100.0f32.try_into().unwrap(),
            ),
            0,
            0.0f32.try_into().unwrap(),
            0.0f32.try_into().unwrap(),
            0.0f32.try_into().unwrap(),
            false,
            0,
            0.0f32.try_into().unwrap(),
            0.0f32.try_into().unwrap(),
            false,
            0.0f32.try_into().unwrap(),
            1,
            0,
            WorkbenchType::Workbench,
            0.0f32.try_into().unwrap(),
            None,
        );

        let item = Item {
            type_id: ItemType::WorkBench as u16,
            data_a: 0,
            data_b: 0,
            selected_sub_item_index: 0,
            padding: 0,
            sub_items: None,
            dynamic_object: Some(AnyDynamicObject::Workbench(Box::new(wb_data))),
        };

        let serialized = item.to_value().unwrap();
        let deserialized = Item::try_from_value(serialized).unwrap();
        assert_eq!(item, deserialized);
    }
}
