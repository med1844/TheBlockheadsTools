// Implements traits fo dynamic object types defined in lib
use super::{
    gpu::{
        BlockUv,
        dw::{
            BuildDwMesh, BuildDwMeshError, CoordOutOfBoundSnafu, DwBlock, DwCapacity,
            DwChunkBufBuilder, DwFace, DwItem, DwItemInstanceRaw, DwQuad, FaceDirection,
            UnknownItemTypeSnafu,
        },
    },
    image_type::ImageType,
    render::{
        ItemGridCallback, ItemGridInstances,
        item_grid::{COL_PX, ITEM_SELECTOR_COLS, ITEM_SELECTOR_ROWS, ITEM_SELECTOR_SIZE, ROW_PX},
    },
};
use eframe::{
    egui::{self},
    egui_wgpu,
};
use snafu::ResultExt;
use std::{hash::Hash, ops::DerefMut};
use strum::IntoEnumIterator;
use the_blockheads_tools_lib::game::{
    block::{BlockContentType, BlockType},
    coord::BlockCoord,
    db::{dynamic_world_v2::DynamicWorldV2, world_v2::WorldV2},
    dynamic_object::{
        AnyDynamicObject, ArtificialLight, DynamicObject, FireObject, GatherBlock, GlowBlock,
        InteractionObject, InteractionObjectType, LightDirection, UniqueID,
        animal::{
            Animal, CaveTroll, ClownFish, Dodo, DodoBreed, Donkey, DropBear, Egg, Scorpion, Shark,
            Yak,
        },
        blockhead::Blockhead,
        chest::{Chest, ChestSlots, ChestType},
        craft::{
            Bed, Boat, Column, ColumnConfiguration, Door, ElevatorMotor, ElevatorShaft, Ladder,
            Mirror, OwnershipSign, Painting, Rail, RailConfiguration, Sign, SignConnectionType,
            Stairs, StairsConfiguration, Torch, TorchConnectionType, TradePortal, TradingPost,
            Window, Wire, WireConfiguration, WireSolidConfiguration,
        },
        dropped_item::DroppedItem,
        plant::{
            CarrotPlant, ChilliPlant, CornPlant, FlaxPlant, KelpPlant, NormalPlant, Plant,
            SunflowerPlant, TomatoPlant, TulipPlant, VinePlant, WheatPlant,
        },
        train::{FreightCar, HandCar, PassengerCar, SteamLocomotive, TrainCar, TrainStation},
        tree::{
            AppleTree, CactusTree, CherryTree, CoconutTree, CoffeeTree, GemTree, LimeTree,
            MangoTree, MapleTree, OrangeTree, PineTree, Tree, TreeFruit, TreeType,
        },
        workbench::{Workbench, WorkbenchType},
    },
    item::{Item, ItemType, PigmentColor, PigmentColors, Slot, Slots},
};

const CUBE_NUM_FACES: usize = 5; // back face never get rendered

#[derive(Debug, Default, PartialEq)]
pub struct ObjFlags {
    pub pos_changed_to: Option<(f32, f32)>,
    pub rebuild_mesh: bool,
}

// helper mod to keep read-only fields private
mod context {
    use super::ObjFlags;
    use the_blockheads_tools_lib::game::dynamic_object::UniqueID;

    #[derive(Debug, Default)]
    pub struct DwUiContext {
        world_width: u32,
        cyclic: bool,
        pub num_dw_objs: u64,
        pub flags: ObjFlags,
    }

    impl DwUiContext {
        pub fn new(world_width: u32, cyclic: bool, flags: ObjFlags, next_unique_id: u64) -> Self {
            Self {
                world_width,
                cyclic,
                flags,
                num_dw_objs: next_unique_id,
            }
        }

        pub fn world_width(&self) -> u32 {
            self.world_width
        }

        pub fn cyclic(&self) -> bool {
            self.cyclic
        }

        pub fn next_unique_id(&mut self) -> UniqueID {
            let unique_id = UniqueID::new(self.num_dw_objs);
            self.num_dw_objs += 1;
            unique_id
        }
    }
}
pub use context::DwUiContext;

trait ToRow {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response;

    fn add_row(&mut self, label: &str, ui: &mut egui::Ui) -> egui::Response {
        ui.label(label);
        let response = self.to_row(ui);
        ui.end_row();
        response
    }
}

impl ToRow for u64 {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(egui::DragValue::new(self))
    }
}

impl ToRow for u32 {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(egui::DragValue::new(self))
    }
}

impl ToRow for u16 {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(egui::DragValue::new(self))
    }
}

impl ToRow for u8 {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(egui::DragValue::new(self))
    }
}

impl ToRow for i32 {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(egui::DragValue::new(self))
    }
}

impl ToRow for String {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.text_edit_singleline(self)
    }
}

impl ToRow for &str {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.label(*self)
    }
}

impl<T: ToRow + Default> ToRow for Option<T> {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let mut is_some = self.is_some();

        ui.horizontal(|ui| {
            // Checkbox to toggle if the Option is None or Some
            if ui.checkbox(&mut is_some, "").changed() {
                if is_some {
                    *self = Some(T::default());
                } else {
                    *self = None;
                }
            }

            if let Some(t) = self {
                t.to_row(ui)
            } else {
                ui.weak("None")
            }
        })
        .inner
    }
}

impl<T: ToGrid + Clone + Default + Send + Sync + 'static> ToGrid for Option<T> {
    fn to_grid(&mut self, _: &mut egui::Ui, _: &mut DwUiContext) {}

    fn add_grid<H: Hash>(&mut self, id: H, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let mut is_some = self.is_some();
        let storage_id = ui.make_persistent_id(&id);
        ui.vertical(|ui| {
            // Checkbox to toggle if the Option is None or Some
            if ui.checkbox(&mut is_some, "").changed() {
                if is_some {
                    let restored_data = ui
                        .data_mut(|d| d.get_temp::<T>(storage_id))
                        .unwrap_or_else(T::default);
                    *self = Some(restored_data);
                } else if let Some(abandoned_data) = self.take() {
                    ui.data_mut(|d| d.insert_temp(storage_id, abandoned_data));
                }
            }

            if let Some(t) = self {
                t.add_grid(id, ui, context);
            } else {
                ui.weak("None");
            }
        });
    }
}

const FLOAT_SPEED: f32 = 0.5;

impl ToRow for f32 {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(egui::DragValue::new(self).speed(FLOAT_SPEED))
    }
}

impl ToRow for f64 {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.add(egui::DragValue::new(self).speed(FLOAT_SPEED))
    }
}

impl ToRow for bool {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.checkbox(self, "")
    }
}

trait ToGrid {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext);
    fn add_grid<H: Hash>(&mut self, id: H, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.push_id(&id, |ui| {
            egui::Grid::new(&id).num_columns(2).show(ui, |ui| {
                self.to_grid(ui, context);
            });
        });
    }
}

impl ToGrid for UniqueID {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.add(egui::DragValue::new(self.inner_mut()));
        if ui.button("Assign new ID").clicked() {
            *self = context.next_unique_id();
        }
        ui.end_row();
    }
}

fn grid_as_row<T: ToGrid, H: Hash>(
    t: &mut T,
    label: &str,
    id: H,
    ui: &mut egui::Ui,
    context: &mut DwUiContext,
) {
    ui.label(label);
    t.add_grid(&id, ui, context);
    ui.end_row();
}

fn grid_as_row_no_push_id<T: ToGrid, H: Hash>(
    t: &mut T,
    label: &str,
    id: H,
    ui: &mut egui::Ui,
    context: &mut DwUiContext,
) {
    ui.label(label);
    egui::Grid::new(&id).num_columns(2).show(ui, |ui| {
        t.add_grid(&id, ui, context);
    });
    ui.end_row();
}

impl ToGrid for DynamicObject {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let mut float_pos_changed = false;
        float_pos_changed |= self.float_pos[0].add_row("floatPos[0]", ui).changed();
        if float_pos_changed {
            let world_width = context.world_width() as f32;
            if context.cyclic() {
                self.float_pos[0] = self.float_pos[0].rem_euclid(world_width);
            } else {
                self.float_pos[0] = self.float_pos[0].max(0.0).min(world_width - 1e-3);
            }
        }
        ui.label("pos_x");
        float_pos_changed |= ui
            .add(
                egui::DragValue::new(&mut self.float_pos[1])
                    .speed(FLOAT_SPEED)
                    .range(0.0..=1024.0),
            )
            .changed();
        ui.end_row();

        let mut int_pos_changed = false;
        int_pos_changed |= self.pos_x.add_row("pos_x", ui).changed();
        if int_pos_changed {
            if context.cyclic() {
                self.pos_x = self.pos_x.rem_euclid(context.world_width());
            } else {
                self.pos_x = self.pos_x.min(context.world_width() - 1);
            }
        }
        ui.label("pos_y");
        int_pos_changed |= ui
            .add(egui::DragValue::new(&mut self.pos_y).range(0..=1023))
            .changed();
        ui.end_row();

        match (float_pos_changed, int_pos_changed) {
            // float takes precedence
            (true, true) | (true, false) => {
                self.pos_x = self.float_pos[0] as u32;
                self.pos_y = self.float_pos[1] as u16;
            }
            (false, true) => {
                self.float_pos[0] = self.pos_x as f32;
                self.float_pos[1] = self.pos_y as f32;
            }
            (false, false) => {}
        }
        if float_pos_changed | int_pos_changed {
            context.flags.pos_changed_to = Some(self.float_pos.into());
            context.flags.rebuild_mesh = true;
        }

        grid_as_row(
            &mut self.unique_id,
            "uniqueID",
            "unique_id_grid",
            ui,
            context,
        );
        self.owner_id.add_row("ownerID", ui);
    }
}

impl<T: Default + Clone + ToGrid> ToGrid for Vec<T> {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                if ui.button("Add").clicked() {
                    self.push(T::default());
                }

                if let Some(last) = self.last()
                    && ui.button("Dup last").clicked()
                {
                    self.push(last.clone());
                }
            });

            let mut to_remove = None;

            for (i, item) in self.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if ui.button("Del").on_hover_text("Remove item").clicked() {
                        to_remove = Some(i);
                    }

                    ui.collapsing(format!("Item #{}", i), |ui| {
                        item.add_grid(format!("item_grid_{}", i), ui, context);
                    });
                });
            }

            // Perform deletion after the loop to avoid borrow checker issues
            if let Some(idx) = to_remove {
                self.remove(idx);
            }
        });
    }
}

impl ToGrid for TreeFruit {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.has_created_free_block_this_season
            .add_row("hasCreatedFreeBlockThisSeason", ui);
        self.pos_x.add_row("pos.x", ui);
        self.pos_y.add_row("pos.y", ui);
    }
}

impl ToGrid for Tree {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.age.add_row("age", ui);
        self.dead.add_row("dead", ui);
        self.time_died.add_row("timeDied", ui);
        self.remove_check_count.add_row("removeCheckCount", ui);
        self.growth_counter.add_row("growthCounter", ui);
        self.growth_rate.add_row("growthRate", ui);
        self.growth_rate_gene.add_row("growthRateGene", ui);
        self.height.add_row("height", ui);
        self.max_age.add_row("maxAge", ui);
        self.max_height.add_row("maxHeight", ui);
        self.max_height_gene.add_row("maxHeightGene", ui);
        self.max_height_reached.add_row("maxHeightReached", ui);
        self.save_time.add_row("saveTime", ui);
        self.tree_season_offset.add_row("treeSeasonOffset", ui);

        grid_as_row(
            &mut self.tree_fruits,
            "treeFruits",
            "tree_fruits_grid",
            ui,
            context,
        );
    }
}

pub(crate) trait InfoUi {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext);
}

impl InfoUi for DynamicObject {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.vertical(|ui| {
            ui.heading("DynamicObject");
            ui.separator();
            self.add_grid("dynamic_object_grid", ui, context);
        });
    }
}

impl InfoUi for Tree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Tree");
            ui.separator();
            self.add_grid("tree_grid", ui, context);
        });
    }
}

impl BuildDwMesh for AppleTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Apple));
        Ok(())
    }
}

impl ToGrid for AppleTree {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.available_food.add_row("availableFood", ui);
    }
}

impl InfoUi for AppleTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("AppleTree");
            ui.separator();
            self.add_grid("apple_tree_grid", ui, context);
        });
    }
}

impl BuildDwMesh for MapleTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::MapleSeed));
        Ok(())
    }
}

impl InfoUi for MapleTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);
    }
}

impl BuildDwMesh for MangoTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Mango));
        Ok(())
    }
}

impl InfoUi for MangoTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);
    }
}

impl ToGrid for PineTree {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.available_food.add_row("availableFood", ui);
    }
}

impl InfoUi for PineTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("PineTree");
            ui.separator();
            self.add_grid("pine_tree_grid", ui, context);
        });
    }
}

impl BuildDwMesh for PineTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Pinecone));
        Ok(())
    }
}

impl ToGrid for CactusTree {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.available_food.add_row("availableFood", ui);
        self.split_direction.add_row("splitDirection", ui);
        self.split_height_a.add_row("splitHeightA", ui);
        self.split_height_b.add_row("splitHeightB", ui);
    }
}

impl InfoUi for CactusTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("CactusTree");
            ui.separator();
            self.add_grid("cactus_tree_grid", ui, context);
        });
    }
}

impl BuildDwMesh for CactusTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::PricklyPear,
        ));
        Ok(())
    }
}

impl InfoUi for CoconutTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);
    }
}

impl BuildDwMesh for CoconutTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Coconut));
        Ok(())
    }
}

impl InfoUi for OrangeTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);
    }
}
impl BuildDwMesh for OrangeTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Orange));
        Ok(())
    }
}

impl InfoUi for CherryTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);
    }
}

impl BuildDwMesh for CherryTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Cherry));
        Ok(())
    }
}

impl InfoUi for CoffeeTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);
    }
}

impl BuildDwMesh for CoffeeTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::CoffeeCherry,
        ));
        Ok(())
    }
}

impl ToGrid for Plant {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.save_time.add_row("saveTime", ui);
        self.season_offset.add_row("seasonOffset", ui);
        self.gather_progress.add_row("gatherProgress", ui);
        self.has_flowered_this_season
            .add_row("hasFloweredThisSeason", ui);
        context.flags.rebuild_mesh |= self.flowering.add_row("flowering", ui).changed();
        self.frozen.add_row("frozen", ui);
        self.age.add_row("age", ui);
        self.max_age.add_row("maxAge", ui);
        self.max_age_gene.add_row("maxAgeGene", ui);
        self.growth_rate.add_row("growthRate", ui);
        self.growth_rate_gene.add_row("growthRateGene", ui);
    }
}

impl InfoUi for Plant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Plant");
            ui.separator();
            self.add_grid("plant_grid", ui, context);
        });
    }
}

fn wrap_combo_box_resp(r: egui::InnerResponse<Option<egui::Response>>) -> egui::Response {
    let mut resp = r.response;

    // we can't merge response from different layers, only certain properties
    if let Some(inner) = r.inner
        && inner.changed()
    {
        resp.mark_changed();
    }
    resp
}

impl ToRow for LightDirection {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("light_direction_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::All, "All")
                        | ui.selectable_value(self, Self::Up, "Up")
                        | ui.selectable_value(self, Self::Down, "Down")
                }),
        )
    }
}

impl ToGrid for ArtificialLight {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.max_red.add_row("maxRed", ui);
        self.max_green.add_row("maxGreen", ui);
        self.max_blue.add_row("maxBlue", ui);
        self.max_heat.add_row("maxHeat", ui);
        self.radius.add_row("radius", ui);
        self.contribution_grid_origin_x
            .add_row("contributionGridOrigin.x", ui);
        self.contribution_grid_origin_y
            .add_row("contributionGridOrigin.y", ui);
        self.light_direction.add_row("lightDirection", ui);
    }
}

impl ToGrid for NormalPlant {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.available_food.add_row("saveTime", ui);
        grid_as_row(
            &mut self.light_dict,
            "lightDict",
            "light_dict_grid",
            ui,
            context,
        );
    }
}

impl InfoUi for NormalPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let plant = self.deref_mut();
        plant.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("NormalPlant");
            ui.separator();
            self.add_grid("normal_plant_grid", ui, context);
        });
    }
}

impl InfoUi for FlaxPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);
    }
}

impl BuildDwMesh for FlaxPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::FlaxPlantFlower
            } else {
                ImageType::FlaxPlant
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl InfoUi for SunflowerPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);
    }
}

impl BuildDwMesh for SunflowerPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::SunflowerPlantFlower
            } else {
                ImageType::SunflowerPlant
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl InfoUi for CornPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);
    }
}

impl BuildDwMesh for CornPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::CornPlantFlower
            } else {
                ImageType::CornPlant
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl ToGrid for Animal {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.save_time.add_row("saveTime", ui);
        self.age.add_row("age", ui);
        self.breed.add_row("breed", ui);
        self.damage.add_row("damage", ui);
        self.fullness.add_row("fullness", ui);
        self.has_been_fed_by_blockhead_or_chest
            .add_row("hasBeenFedByBlockheadOrChest", ui);
        self.has_bred.add_row("hasBred", ui);
        self.lay_cooldown_timer.add_row("layCooldownTimer", ui);
        self.lay_timer.add_row("layTimer", ui);
        self.mate_breed.add_row("mateBreed", ui);
        self.mate_cooldown_timer.add_row("mateCooldownTimer", ui);
        self.tame_cooldown_timer.add_row("tameCooldownTimer", ui);
        let tame_counts_str = format!("{:#?}", self.tame_counts_by_client_id);
        tame_counts_str.as_str().add_row("tameCountsByClientID", ui);
        self.tamed_client_id.add_row("tamedClientID", ui);
    }
}

impl InfoUi for Animal {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Animal");
            ui.separator();
            self.add_grid("animal_grid", ui, context);
        });
    }
}

impl InfoUi for Dodo {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);
    }
}

impl BuildDwMesh for Dodo {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::DodoFeather,
        ));
        Ok(())
    }
}

impl ToGrid for DroppedItem {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.bounce_timer.add_row("bounceTimer", ui);
        self.creation_time.add_row("creationTime", ui);
        self.fall_speed.add_row("fallSpeed", ui);
        self.hovers.add_row("hovers", ui);
        self.float_pos_vx.add_row("floatPos[VX]", ui);
        self.float_pos_vy.add_row("floatPos[VY]", ui);
        grid_as_row_no_push_id(&mut self.item, "item", "item_grid", ui, context);
    }
}

impl InfoUi for DroppedItem {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("DroppedItem");
            ui.separator();
            self.add_grid("dropped_item_grid", ui, context);
        });
    }
}

impl BuildDwMesh for DroppedItem {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            self.item.item_type().context(UnknownItemTypeSnafu {
                item: self.item.clone(),
            })?,
        ));
        Ok(())
    }
}

impl<const N: usize> ToRow for [f32; N] {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.horizontal(|ui| {
            self.iter_mut()
                .map(|v| v.to_row(ui))
                .reduce(|mut acc, r| {
                    acc |= r;
                    acc
                })
                .expect("N is non-zero")
        })
        .inner
    }
}

impl ToGrid for FireObject {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.burn_timer.add_row("burnTimer", ui);
        self.spread_timer.add_row("spreadTimer", ui);
        grid_as_row_no_push_id(
            &mut self.light_dict,
            "lightDict",
            "light_dict_grid",
            ui,
            context,
        );
    }
}

impl InfoUi for FireObject {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("FireObject");
            ui.separator();
            self.add_grid("fire_object_grid", ui, context);
        });
    }
}

impl BuildDwMesh for FireObject {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            ImageType::FireFlame0,
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            3.0,
        ));
        Ok(())
    }
}

struct HandleItemGridDragResult {
    hovered_idx: Option<usize>,
    viewport: egui::Rect,
}

fn handle_item_grid_drag(
    ui: &mut egui::Ui,
    scroll_id: egui::Id,
    max_size: egui::Vec2,
    rect: egui::Rect,
    num_col: usize,
    num_row: usize,
    response: &egui::Response,
) -> HandleItemGridDragResult {
    let mut scroll_offset: egui::Vec2 =
        ui.data_mut(|d| d.get_temp(scroll_id).unwrap_or(egui::Vec2::ZERO));
    let mut drag_delta = response.drag_delta();
    if drag_delta != egui::Vec2::ZERO {
        let max_offset = max_size - rect.size();

        // 1. Calculate the minimum allowed drag delta.
        // If we're already out of bounds (scroll_offset > max_offset), this floors at 0.0.
        // If we're in bounds, this floors at the exact distance to the max_offset.
        let min_delta = (scroll_offset - max_offset).min(egui::Vec2::ZERO);

        // 2. Cap the drag_delta so it never pushes us further out of bounds.
        drag_delta = drag_delta.max(min_delta);
        scroll_offset = (scroll_offset - drag_delta).max(egui::Vec2::ZERO);
        ui.data_mut(|d| d.insert_temp(scroll_id, scroll_offset));
    }
    let viewport = egui::Rect::from_min_size(scroll_offset.to_pos2(), rect.size());

    let mut hovered_idx = None;
    if let Some(pos) = response.hover_pos() {
        let rel = pos + scroll_offset - rect.min;
        let col = (rel.x / COL_PX).floor() as usize;
        let row = (rel.y / ROW_PX).floor() as usize;

        if col < num_col && row < num_row {
            hovered_idx = Some(row * num_col + col);
        }
    }

    HandleItemGridDragResult {
        hovered_idx,
        viewport,
    }
}

impl ToRow for ItemType {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let item_type_str: &'static str = (*self).into();

        let mut resp = ui.button(item_type_str);
        let window_id = resp.id.with("item_type_window");

        let mut is_open = ui.data_mut(|d| d.get_temp(window_id).unwrap_or(false));

        if resp.clicked() {
            is_open = !is_open;
            ui.data_mut(|d| d.insert_temp(window_id, is_open));
        }

        if is_open {
            let mut keep_open = true;
            let scroll_id = window_id.with("scroll_offset");
            let hovered_idx_id = window_id.with("hovered_item");

            egui::Window::new("Select ItemType")
                .id(window_id)
                .open(&mut keep_open)
                .resizable(true)
                .default_width(ITEM_SELECTOR_SIZE.x)
                .default_height(ITEM_SELECTOR_SIZE.y + 17.65625) // default label height is 14.65625, spacing is 3
                .show(ui.ctx(), |ui| {
                    // ui.available_size() will return all space available within the window.
                    // It won't save space for ui.label if we put it after the gpu-rendered part.
                    // The window height will, as the result, increase indefinitely.
                    //
                    // Either we subtract the size of ui.label from ui.available_size()
                    // then use ui.with_layout(Layout::bottom_up), or we accept 1 frame latency
                    // by storing the hovered_item and use it in next frame.
                    //
                    // You don't know the size of ui.label until you add it. There's no way to solve
                    // this circular dependency with egui.
                    //
                    // For now we accept 1 frame lag and some extra memory usage.
                    let mut hovered_idx: Option<usize> =
                        ui.data_mut(|d| d.get_temp::<Option<usize>>(hovered_idx_id).flatten());
                    let text_h = ui
                        .label(
                            if let Some(idx) = hovered_idx.take()
                                && let Some(item_type) = ItemType::iter().nth(idx)
                            {
                                let name: &'static str = item_type.into();
                                name
                            } else {
                                ""
                            },
                        )
                        .rect
                        .height();

                    let (rect, response) = ui.allocate_exact_size(
                        ui.available_size().min(ITEM_SELECTOR_SIZE),
                        egui::Sense::all(),
                    );
                    let rect = rect.intersect(ui.ctx().content_rect());

                    let HandleItemGridDragResult {
                        hovered_idx,
                        viewport,
                    } = handle_item_grid_drag(
                        ui,
                        scroll_id,
                        ITEM_SELECTOR_SIZE,
                        rect,
                        ITEM_SELECTOR_COLS as usize,
                        ITEM_SELECTOR_ROWS as usize,
                        &response,
                    );
                    ui.data_mut(|d| d.insert_temp(hovered_idx_id, hovered_idx));

                    if response.clicked()
                        && let Some(idx) = hovered_idx
                        && let Ok(new_item_type) = ItemType::from_idx(idx)
                        && *self != new_item_type
                    {
                        *self = new_item_type;
                        resp.mark_changed();
                    }

                    ui.painter().add(egui_wgpu::Callback::new_paint_callback(
                        rect,
                        ItemGridCallback {
                            hovered_index: hovered_idx.map(|i| i as u32),
                            selected_index: Some(self.to_idx() as u32),
                            viewport,
                            pixels_per_point: ui.pixels_per_point(),
                            id: ui.id(),
                            instances: ItemGridInstances::Items,
                        },
                    ));

                    ui.set_max_height(text_h + rect.height());
                });

            if !keep_open {
                ui.data_mut(|d| d.insert_temp(window_id, false));
            }
        }

        resp
    }
}

impl ToRow for TorchConnectionType {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("torch_connection_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Bg, "Background")
                        | ui.selectable_value(self, Self::Left, "Left")
                        | ui.selectable_value(self, Self::Ground, "Ground")
                        | ui.selectable_value(self, Self::Right, "Right")
                        | ui.selectable_value(self, Self::Mg, "Middleground")
                }),
        )
    }
}

impl ToGrid for Torch {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        // weird bug happens if we push id
        // there will be vertical space above rows
        // rows will be out of the bound and overlap with other rows
        // TODO figure out why this happens
        grid_as_row_no_push_id(
            &mut self.light_dict,
            "lightDict",
            "light_dict_grid",
            ui,
            context,
        );
        context.flags.rebuild_mesh |= self.connection_type.add_row("connectionType", ui).changed();
        context.flags.rebuild_mesh |= self.item_type.add_row("itemType", ui).changed();
        self.data_a.add_row("dataA", ui);
        self.data_b.add_row("dataB", ui);
    }
}

impl InfoUi for Torch {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Torch");
            ui.separator();
            self.add_grid("torch_grid", ui, context);
        });
    }
}

struct FrontTorchFace {
    bottom_left: [f32; 3],
    uv_min_max: [[f32; 2]; 2],
}

impl FrontTorchFace {
    const THETA: f32 = 0.3;
}

impl DwQuad for FrontTorchFace {
    fn quad(&self) -> [[f32; 3]; 4] {
        let [x, y, z] = self.bottom_left;
        let [w, h] = [1.0; 2];
        [
            [x, y, z],
            [x + w, y, z],
            [x + w, y + h * Self::THETA.cos(), z + h * Self::THETA.sin()],
            [x, y + h * Self::THETA.cos(), z + h * Self::THETA.sin()],
        ]
    }

    fn normal(&self) -> [f32; 3] {
        [0.0, -Self::THETA.sin(), Self::THETA.cos()]
    }

    fn uv_min_max(&self) -> [[f32; 2]; 2] {
        self.uv_min_max
    }
}

struct RotatedTorchFace {
    bottom_left: [f32; 3],
    uv_min_max: [[f32; 2]; 2],
    theta: f32,
}

impl RotatedTorchFace {
    const THETA: f32 = 0.6;
}

impl DwQuad for RotatedTorchFace {
    fn quad(&self) -> [[f32; 3]; 4] {
        let [b, l, z] = self.bottom_left;
        let [w, h] = [1.0; 2];
        let [w_2, h_2] = [w / 2.0, h / 2.0];
        let rotation_mat = glam::Mat2::from_angle(self.theta);
        [[-w_2, -h_2], [w_2, -h_2], [w_2, h_2], [-w_2, h_2]].map(|[x, y]| {
            // rotated radius
            let [rw_2, rh_2] = rotation_mat.mul_vec2(glam::Vec2::new(x, y)).to_array();
            [b + rw_2, l + rh_2, z]
        })
    }

    fn normal(&self) -> [f32; 3] {
        [0.0, 0.0, 1.0]
    }

    fn uv_min_max(&self) -> [[f32; 2]; 2] {
        self.uv_min_max
    }
}

fn add_torch_quad(
    connection_type: TorchConnectionType,
    image_type: ImageType,
    float_pos: [f32; 2],
    w: u8,
    h: u8,
    builder: &mut DwChunkBufBuilder,
) {
    let [x, y] = float_pos;
    match connection_type {
        TorchConnectionType::Bg => {
            builder.add_quad(FrontTorchFace {
                bottom_left: [x - 0.5, y, 1.0],
                uv_min_max: image_type.uv_min_max(w, h),
            });
        }
        TorchConnectionType::Left => {
            builder.add_quad(RotatedTorchFace {
                bottom_left: [
                    x - (1.0 - RotatedTorchFace::THETA.sin()) / 2.0,
                    y + 0.5,
                    2.0,
                ],
                uv_min_max: image_type.uv_min_max(w, h),
                theta: -RotatedTorchFace::THETA,
            });
        }
        TorchConnectionType::Ground => {
            builder.add_face(DwFace::new_sprite(
                image_type,
                [0.5, 0.0],
                float_pos,
                [w, h],
                2.0,
            ));
        }
        TorchConnectionType::Right => {
            builder.add_quad(RotatedTorchFace {
                bottom_left: [
                    x + (1.0 - RotatedTorchFace::THETA.sin()) / 2.0,
                    y + 0.5,
                    2.0,
                ],
                uv_min_max: image_type.uv_min_max(w, h),
                theta: RotatedTorchFace::THETA,
            });
        }
        TorchConnectionType::Mg => {
            builder.add_quad(FrontTorchFace {
                bottom_left: [x - 0.5, y, 2.0],
                uv_min_max: image_type.uv_min_max(w, h),
            });
        }
    }
}

impl BuildDwMesh for Torch {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity { quads: 1, items: 1 });

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        let add_1x1_quad = |builder: &mut DwChunkBufBuilder, image_type: ImageType| {
            add_torch_quad(
                self.connection_type,
                image_type,
                self.float_pos,
                1,
                1,
                builder,
            );
        };
        let add_1x1_sprite = |builder: &mut DwChunkBufBuilder, image_type: ImageType| {
            builder.add_face(DwFace::new_sprite(
                image_type,
                [0.5, 0.0],
                self.float_pos,
                [1, 1],
                1.0,
            ));
        };
        let add_2x2_sprite = |builder: &mut DwChunkBufBuilder, image_type: ImageType| {
            builder.add_face(DwFace::new_sprite(
                image_type,
                [1.0, 1.0],
                self.float_pos,
                [2, 2],
                2.0,
            ));
        };

        match self.item_type {
            ItemType::Torch => add_1x1_quad(builder, ImageType::BasicTorch0),
            ItemType::IceTorch => add_1x1_quad(builder, ImageType::IceTorch0),
            ItemType::OilLantern => add_1x1_quad(builder, ImageType::ClayLantern0),
            ItemType::SteelLantern => add_1x1_quad(builder, ImageType::SteelLantern0),
            ItemType::SteelDownlight => add_1x1_quad(builder, ImageType::SteelDownlight),
            ItemType::SteelUplight => add_1x1_quad(builder, ImageType::SteelUplight),
            ItemType::Amethyst => add_1x1_sprite(builder, ImageType::Amethyst),
            ItemType::Sapphire => add_1x1_sprite(builder, ImageType::Sapphire),
            ItemType::Emerald => add_1x1_sprite(builder, ImageType::Emerald),
            ItemType::Ruby => add_1x1_sprite(builder, ImageType::Ruby),
            ItemType::Diamond => add_1x1_sprite(builder, ImageType::Diamond),
            ItemType::AmethystChandelier => add_2x2_sprite(builder, ImageType::AmethystChandelier),
            ItemType::SapphireChandelier => add_2x2_sprite(builder, ImageType::SapphireChandelier),
            ItemType::EmeraldChandelier => add_2x2_sprite(builder, ImageType::EmeraldChandelier),
            ItemType::RubyChandelier => add_2x2_sprite(builder, ImageType::RubyChandelier),
            ItemType::DiamondChandelier => add_2x2_sprite(builder, ImageType::DiamondChandelier),
            _ => builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type)),
        }
        Ok(())
    }
}

impl ToRow for BlockType {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("block_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Stone, "Stone")
                        | ui.selectable_value(self, Self::Air, "Air")
                        | ui.selectable_value(self, Self::Water, "Water")
                        | ui.selectable_value(self, Self::Ice, "Ice")
                        | ui.selectable_value(self, Self::Snow, "Snow")
                        | ui.selectable_value(self, Self::Dirt, "Dirt")
                        | ui.selectable_value(self, Self::DesertSand, "DesertSand")
                        | ui.selectable_value(self, Self::BeachSand, "BeachSand")
                        | ui.selectable_value(self, Self::Wood, "Wood")
                        | ui.selectable_value(self, Self::MinedStone, "MinedStone")
                        | ui.selectable_value(self, Self::RedBrick, "RedBrick")
                        | ui.selectable_value(self, Self::Limestone, "Limestone")
                        | ui.selectable_value(self, Self::MinedLimestone, "MinedLimestone")
                        | ui.selectable_value(self, Self::Marble, "Marble")
                        | ui.selectable_value(self, Self::MinedMarble, "MinedMarble")
                        | ui.selectable_value(self, Self::TimeCrystal, "TimeCrystal")
                        | ui.selectable_value(self, Self::SandStone, "SandStone")
                        | ui.selectable_value(self, Self::MinedSandStone, "MinedSandStone")
                        | ui.selectable_value(self, Self::RedMarble, "RedMarble")
                        | ui.selectable_value(self, Self::MinedRedMarble, "MinedRedMarble")
                        | ui.selectable_value(self, Self::Glass, "Glass")
                        | ui.selectable_value(self, Self::SpawnPortalBase, "SpawnPortalBase")
                        | ui.selectable_value(self, Self::GoldBlock, "GoldBlock")
                        | ui.selectable_value(self, Self::GrassDirt, "GrassDirt")
                        | ui.selectable_value(self, Self::SnowDirt, "SnowDirt")
                        | ui.selectable_value(self, Self::LapisLazuli, "LapisLazuli")
                        | ui.selectable_value(self, Self::MinedLapisLazuli, "MinedLapisLazuli")
                        | ui.selectable_value(self, Self::Lava, "Lava")
                        | ui.selectable_value(self, Self::ReinforcedPlatform, "ReinforcedPlatform")
                        | ui.selectable_value(
                            self,
                            Self::SpawnPortalBaseAmethyst,
                            "SpawnPortalBaseAmethyst",
                        )
                        | ui.selectable_value(
                            self,
                            Self::SpawnPortalBaseSapphire,
                            "SpawnPortalBaseSapphire",
                        )
                        | ui.selectable_value(
                            self,
                            Self::SpawnPortalBaseEmerald,
                            "SpawnPortalBaseEmerald",
                        )
                        | ui.selectable_value(
                            self,
                            Self::SpawnPortalBaseRuby,
                            "SpawnPortalBaseRuby",
                        )
                        | ui.selectable_value(
                            self,
                            Self::SpawnPortalBaseDiamond,
                            "SpawnPortalBaseDiamond",
                        )
                        | ui.selectable_value(self, Self::NorthPole, "NorthPole")
                        | ui.selectable_value(self, Self::SouthPole, "SouthPole")
                        | ui.selectable_value(self, Self::WestPole, "WestPole")
                        | ui.selectable_value(self, Self::EastPole, "EastPole")
                        | ui.selectable_value(self, Self::PortalBase, "PortalBase")
                        | ui.selectable_value(self, Self::PortalBaseAmethyst, "PortalBaseAmethyst")
                        | ui.selectable_value(self, Self::PortalBaseSapphire, "PortalBaseSapphire")
                        | ui.selectable_value(self, Self::PortalBaseEmerald, "PortalBaseEmerald")
                        | ui.selectable_value(self, Self::PortalBaseRuby, "PortalBaseRuby")
                        | ui.selectable_value(self, Self::PortalBaseDiamond, "PortalBaseDiamond")
                        | ui.selectable_value(self, Self::Compost, "Compost")
                        | ui.selectable_value(self, Self::GrassCompost, "GrassCompost")
                        | ui.selectable_value(self, Self::SnowCompost, "SnowCompost")
                        | ui.selectable_value(self, Self::Basalt, "Basalt")
                        | ui.selectable_value(self, Self::MinedBasalt, "MinedBasalt")
                        | ui.selectable_value(self, Self::CopperBlock, "CopperBlock")
                        | ui.selectable_value(self, Self::TinBlock, "TinBlock")
                        | ui.selectable_value(self, Self::BronzeBlock, "BronzeBlock")
                        | ui.selectable_value(self, Self::IronBlock, "IronBlock")
                        | ui.selectable_value(self, Self::SteelBlock, "SteelBlock")
                        | ui.selectable_value(self, Self::BlackSand, "BlackSand")
                        | ui.selectable_value(self, Self::BlackGlass, "BlackGlass")
                        | ui.selectable_value(self, Self::TradePortalBase, "TradePortalBase")
                        | ui.selectable_value(
                            self,
                            Self::TradePortalBaseAmethyst,
                            "TradePortalBaseAmethyst",
                        )
                        | ui.selectable_value(
                            self,
                            Self::TradePortalBaseSapphire,
                            "TradePortalBaseSapphire",
                        )
                        | ui.selectable_value(
                            self,
                            Self::TradePortalBaseEmerald,
                            "TradePortalBaseEmerald",
                        )
                        | ui.selectable_value(
                            self,
                            Self::TradePortalBaseRuby,
                            "TradePortalBaseRuby",
                        )
                        | ui.selectable_value(
                            self,
                            Self::TradePortalBaseDiamond,
                            "TradePortalBaseDiamond",
                        )
                        | ui.selectable_value(self, Self::PlatinumBlock, "PlatinumBlock")
                        | ui.selectable_value(self, Self::TitaniumBlock, "TitaniumBlock")
                        | ui.selectable_value(self, Self::CarbonFiberBlock, "CarbonFiberBlock")
                        | ui.selectable_value(self, Self::Gravel, "Gravel")
                        | ui.selectable_value(self, Self::AmethystBlock, "AmethystBlock")
                        | ui.selectable_value(self, Self::SapphireBlock, "SapphireBlock")
                        | ui.selectable_value(self, Self::EmeraldBlock, "EmeraldBlock")
                        | ui.selectable_value(self, Self::RubyBlock, "RubyBlock")
                        | ui.selectable_value(self, Self::DiamondBlock, "DiamondBlock")
                        | ui.selectable_value(self, Self::Plaster, "Plaster")
                        | ui.selectable_value(self, Self::LuminousPlaster, "LuminousPlaster")
                }),
        )
    }
}

impl ToGrid for GlowBlock {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        grid_as_row_no_push_id(
            &mut self.light_dict,
            "lightDict",
            "light_dict_grid",
            ui,
            context,
        );
        self.tile_type.add_row("tileType", ui);
    }
}

impl InfoUi for GlowBlock {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("GlowBlock");
            ui.separator();
            self.add_grid("glow_block_grid", ui, context);
        });
    }
}

impl BuildDwMesh for GlowBlock {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        // The correct way is to render with light.png; however dw only accepts tile_map and items texture.
        // We will keep the pipeline simple by repurposing items that are not obtainable in game
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Pigment));
        Ok(())
    }
}

fn add_pigment_color(ui: &mut egui::Ui, i: usize, color: &mut PigmentColor) -> egui::Response {
    wrap_combo_box_resp(
        egui::ComboBox::from_id_salt(ui.id().with(i))
            .selected_text(format!("{:?}", color))
            .show_ui(ui, |ui| {
                ui.selectable_value(color, PigmentColor::Transparent, "Transparent")
                    | ui.selectable_value(color, PigmentColor::MarbleWhite, "MarbleWhite")
                    | ui.selectable_value(color, PigmentColor::CarbonBlack, "CarbonBlack")
                    | ui.selectable_value(color, PigmentColor::RedOchre, "RedOchre")
                    | ui.selectable_value(color, PigmentColor::IndianYellow, "IndianYellow")
                    | ui.selectable_value(color, PigmentColor::UltraMarineBlue, "UltraMarineBlue")
                    | ui.selectable_value(color, PigmentColor::EmeraldGreen, "EmeraldGreen")
                    | ui.selectable_value(color, PigmentColor::TyrianPurple, "TyrianPurple")
                    | ui.selectable_value(color, PigmentColor::CopperBlue, "CopperBlue")
            }),
    )
}

impl ToRow for PigmentColors {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        ui.vertical(|ui| {
            self.pigments
                .iter_mut()
                .enumerate()
                .map(|(i, pigment)| add_pigment_color(ui, i, pigment))
                .reduce(|mut acc, r| {
                    acc |= r;
                    acc
                })
                .expect("MAX_COLORS is non-zero")
        })
        .inner
    }
}

impl ToGrid for Ladder {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.paint_color.add_row("paintColor", ui);
        self.item_type.add_row("itemType", ui);
    }
}

impl InfoUi for Ladder {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Ladder");
            ui.separator();
            self.add_grid("ladder_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Ladder {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            ImageType::Ladder,
            [0.5, 0.0],
            self.float_pos,
            [1, 1],
            2.0,
        ));
        Ok(())
    }
}

impl ToGrid for Door {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        context.flags.rebuild_mesh |= self.item_type.add_row("itemType", ui).changed();
        self.blocked.add_row("blocked", ui);
        self.iron_place_client_id.add_row("ironPlaceClientId", ui);
    }
}

impl InfoUi for Door {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Door");
            ui.separator();
            self.add_grid("door_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Door {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity { items: 0, quads: 2 });

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        let [x, y] = self.float_pos;
        let z = 2.0;
        let image_type = match self.item_type {
            ItemType::Door => ImageType::Door,
            ItemType::IronDoor => ImageType::IronDoor,
            ItemType::Trapdoor => ImageType::DoorTop,
            ItemType::IronTrapdoor => ImageType::IronDoorTop,
            ItemType::WoodenGate => ImageType::Gate,
            _ => {
                builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type));
                return Ok(());
            }
        };
        match self.item_type {
            ItemType::Door | ItemType::IronDoor => {
                builder.add_face(DwFace::from_tile_map(
                    image_type,
                    FaceDirection::Left,
                    [x - 0.5, y, z],
                    [1, 2],
                ));
                builder.add_face(DwFace::from_tile_map(
                    image_type,
                    FaceDirection::Right,
                    [x + 0.5, y, z],
                    [1, 2],
                ));
            }
            ItemType::Trapdoor | ItemType::IronTrapdoor => {
                builder.add_face(DwFace::from_tile_map(
                    image_type,
                    FaceDirection::Up,
                    [x - 0.5, y + 1.0, z + 1.0],
                    [1, 1],
                ));
                builder.add_face(DwFace::from_tile_map(
                    image_type,
                    FaceDirection::Down,
                    [x - 0.5, y, z + 1.0],
                    [1, 1],
                ));
            }
            ItemType::WoodenGate => {
                builder.add_face(DwFace::from_tile_map(
                    ImageType::Gate,
                    FaceDirection::Left,
                    [x, y, 2.0],
                    [1, 1],
                ));
            }
            // SAFETY: previous match have failed this arm
            _ => unreachable!(),
        }
        Ok(())
    }
}

impl ToGrid for Bed {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        context.flags.rebuild_mesh |= self.item_type.add_row("itemType", ui).changed();
        self.bedding_color.add_row("beddingColor", ui);
    }
}

impl InfoUi for Bed {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Bed");
            ui.separator();
            self.add_grid("bed_grid", ui, context);
        });
    }
}

// TODO render comforter & pillow
fn draw_bed(
    float_pos: [f32; 2],
    flipped: bool,
    frame: ImageType,
    top: ImageType,
    head: ImageType,
    builder: &mut DwChunkBufBuilder,
) {
    let [x, y] = float_pos;
    let mut face = DwFace::from_tile_map(
        frame,
        FaceDirection::Front,
        [x - if flipped { 1.5 } else { 0.5 }, y, 2.0],
        [2, 1],
    );
    if flipped {
        face.mirror_uv_h();
    }
    builder.add_face(face);

    let mut face = DwFace::from_tile_map(
        frame,
        FaceDirection::Front,
        [x - if flipped { 1.5 } else { 0.5 }, y, 1.0],
        [2, 1],
    );
    if flipped {
        face.mirror_uv_h();
    }
    builder.add_face(face);

    let top_height = 6.0 / 16.0;
    let mut face = DwFace::from_tile_map(
        top,
        FaceDirection::Up,
        [x - if flipped { 1.5 } else { 0.5 }, y + top_height, 2.0],
        [2, 1],
    );
    if flipped {
        face.mirror_uv_h();
    }
    builder.add_face(face);

    let offset = 1.0 / 32.0; // middle of a pixel
    let mut face = DwFace::from_tile_map(
        head,
        FaceDirection::Left,
        [
            x + if flipped { 0.5 - offset } else { -0.5 + offset },
            y,
            1.0,
        ],
        [1, 1],
    );
    if flipped {
        face.mirror_uv_h();
    }
    builder.add_face(face);
}

impl BuildDwMesh for Bed {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity { items: 1, quads: 5 });

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        match self.item_type {
            ItemType::Bed | ItemType::SoftBed | ItemType::RainbowSoftBed => {
                draw_bed(
                    self.float_pos,
                    self.flipped,
                    ImageType::WoodBed,
                    ImageType::WoodBedTop,
                    ImageType::WoodBedHead,
                    builder,
                );
            }
            ItemType::GoldenBed | ItemType::RainbowGoldenBed => {
                draw_bed(
                    self.float_pos,
                    self.flipped,
                    ImageType::GoldBed,
                    ImageType::GoldBedTop,
                    ImageType::GoldBedHead,
                    builder,
                );
            }
            _ => {
                builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type));
            }
        }
        Ok(())
    }
}

impl ToGrid for DropBear {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.courage_meter.add_row("courageMeter", ui);
        self.drop_pos_x.add_row("dropPos.X", ui);
        self.drop_pos_y.add_row("dropPos.Y", ui);
        self.drop_speed.add_row("dropSpeed", ui);
        self.dropping.add_row("dropping", ui);
        self.goal_tree_direction.add_row("goalTreeDirection", ui);
        self.on_ground.add_row("onGround", ui);
        self.provoke_meter.add_row("provokeMeter", ui);
    }
}

impl InfoUi for DropBear {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("DropBear");
            ui.separator();
            self.add_grid("drop_bear_grid", ui, context);
        });
    }
}

impl BuildDwMesh for DropBear {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Fur));
        Ok(())
    }
}

impl ToGrid for GatherBlock {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.timer.add_row("", ui);
        self.last_known_gather_value.add_row("", ui);
    }
}

impl InfoUi for GatherBlock {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("GatherBlock");
            ui.separator();
            self.add_grid("gather_block_grid", ui, context);
        });
    }
}

impl BuildDwMesh for GatherBlock {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Clothing));
        Ok(())
    }
}

impl InfoUi for CarrotPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);
    }
}

impl BuildDwMesh for CarrotPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::CarrotFlower
            } else {
                ImageType::CarrotPlant
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl InfoUi for Donkey {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);
    }
}

impl BuildDwMesh for Donkey {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::CarrotOnAStick,
        ));
        Ok(())
    }
}

impl ToRow for DodoBreed {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("dodo_breed_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Standard, "Standard")
                        | ui.selectable_value(self, Self::Stone, "Stone")
                        | ui.selectable_value(self, Self::Limestone, "Limestone")
                        | ui.selectable_value(self, Self::Sandstone, "Sandstone")
                        | ui.selectable_value(self, Self::Marble, "Marble")
                        | ui.selectable_value(self, Self::RedMarble, "RedMarble")
                        | ui.selectable_value(self, Self::Lapis, "Lapis")
                        | ui.selectable_value(self, Self::Dirt, "Dirt")
                        | ui.selectable_value(self, Self::Compost, "Compost")
                        | ui.selectable_value(self, Self::Wood, "Wood")
                        | ui.selectable_value(self, Self::Gravel, "Gravel")
                        | ui.selectable_value(self, Self::Sand, "Sand")
                        | ui.selectable_value(self, Self::BlackSand, "BlackSand")
                        | ui.selectable_value(self, Self::Glass, "Glass")
                        | ui.selectable_value(self, Self::BlackGlass, "BlackGlass")
                        | ui.selectable_value(self, Self::Clay, "Clay")
                        | ui.selectable_value(self, Self::RedBrick, "RedBrick")
                        | ui.selectable_value(self, Self::Flint, "Flint")
                        | ui.selectable_value(self, Self::Coal, "Coal")
                        | ui.selectable_value(self, Self::Oil, "Oil")
                        | ui.selectable_value(self, Self::Fuel, "Fuel")
                        | ui.selectable_value(self, Self::Copper, "Copper")
                        | ui.selectable_value(self, Self::Tin, "Tin")
                        | ui.selectable_value(self, Self::Iron, "Iron")
                        | ui.selectable_value(self, Self::Gold, "Gold")
                        | ui.selectable_value(self, Self::Titanium, "Titanium")
                        | ui.selectable_value(self, Self::Platinum, "Platinum")
                        | ui.selectable_value(self, Self::Amethyst, "Amethyst")
                        | ui.selectable_value(self, Self::Sapphire, "Sapphire")
                        | ui.selectable_value(self, Self::Emerald, "Emerald")
                        | ui.selectable_value(self, Self::Ruby, "Ruby")
                        | ui.selectable_value(self, Self::Diamond, "Diamond")
                        | ui.selectable_value(self, Self::Rainbow, "Rainbow")
                }),
        )
    }
}

impl ToGrid for Egg {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.genes_dict.breed.add_row("breed", ui);
        self.hatch_timer.add_row("hatchTimer", ui);
        self.save_time.add_row("saveTime", ui);
    }
}

impl InfoUi for Egg {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Egg");
            ui.separator();
            self.add_grid("egg_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Egg {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        // TODO add render egg with real breed textures
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::DodoEgg));
        Ok(())
    }
}

impl ToGrid for Window {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        context.flags.rebuild_mesh |= self.item_type.add_row("itemType", ui).changed();
    }
}

impl InfoUi for Window {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Window");
            ui.separator();
            self.add_grid("window_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Window {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            match self.item_type {
                ItemType::Window => ImageType::Window,
                ItemType::BlackWindow => ImageType::BlackWindow,
                _ => {
                    builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type));
                    return Ok(());
                }
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 1],
            1.0,
        ));
        Ok(())
    }
}

impl InfoUi for Boat {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);
    }
}

impl BuildDwMesh for Boat {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Boat));
        Ok(())
    }
}

impl InfoUi for ChilliPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);
    }
}

impl BuildDwMesh for ChilliPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::ChilliPlantFlower
            } else {
                ImageType::ChilliPlant
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl ToGrid for KelpPlant {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.growth_timer.add_row("growthTimer", ui);
        context.flags.rebuild_mesh |= self
            .number_of_occupied_tiles_above
            .add_row("numberOfOccupiedTilesAbove", ui)
            .changed();
    }
}

impl InfoUi for KelpPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("KelpPlant");
            ui.separator();
            self.add_grid("kelp_plant_grid", ui, context);
        });
    }
}

impl BuildDwMesh for KelpPlant {
    fn capacity(&self) -> DwCapacity {
        let len = self.number_of_occupied_tiles_above as usize + 1;
        DwCapacity {
            items: 0,
            quads: if len == 0 { 0 } else { len / 2 + 1 },
        }
    }

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        let mut len = self.number_of_occupied_tiles_above + 1;
        let [x, mut y] = self.float_pos;
        while len >= 3 {
            builder.add_face(DwFace::new_sprite(
                ImageType::KelpPlant,
                [0.5, 0.0],
                [x, y],
                [1, 2],
                2.0,
            ));
            y += 2.0;
            len -= 2;
        }
        match len {
            1 => {
                builder.add_face(DwFace::new_sprite(
                    ImageType::KelpPlantOddLenTop,
                    [0.5, 0.0],
                    [x, y],
                    [1, 1],
                    2.0,
                ));
            }
            2 => {
                builder.add_face(DwFace::new_sprite(
                    ImageType::KelpPlant,
                    [0.5, 0.0],
                    [x, y],
                    [1, 1],
                    2.0,
                ));
                builder.add_face(DwFace::new_sprite(
                    ImageType::KelpPlantEvenLenTop,
                    [0.5, 0.0],
                    [x, y + 1.0],
                    [1, 1],
                    2.0,
                ));
            }
            _ => {}
        }
        Ok(())
    }
}

impl InfoUi for ClownFish {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);
    }
}

impl BuildDwMesh for ClownFish {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::FishBucket));
        Ok(())
    }
}

impl InfoUi for Shark {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);
    }
}

impl BuildDwMesh for Shark {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::SharkBucket,
        ));
        Ok(())
    }
}

impl InfoUi for LimeTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);
    }
}

impl BuildDwMesh for LimeTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Lime));
        Ok(())
    }
}

impl ToRow for WireConfiguration {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("wire_configuration_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Undefined, "Undefined")
                        | ui.selectable_value(self, Self::AllConnections, "AllConnections")
                        | ui.selectable_value(self, Self::NoConnections, "NoConnections")
                        | ui.selectable_value(self, Self::AboveBelowOnly, "AboveBelowOnly")
                        | ui.selectable_value(self, Self::AboveBelowLeft, "AboveBelowLeft")
                        | ui.selectable_value(self, Self::AboveBelowRight, "AboveBelowRight")
                        | ui.selectable_value(self, Self::LeftRightOnly, "LeftRightOnly")
                        | ui.selectable_value(self, Self::LeftRightUp, "LeftRightUp")
                        | ui.selectable_value(self, Self::LeftRightDown, "LeftRightDown")
                        | ui.selectable_value(self, Self::LeftDown, "LeftDown")
                        | ui.selectable_value(self, Self::LeftUp, "LeftUp")
                        | ui.selectable_value(self, Self::RightDown, "RightDown")
                        | ui.selectable_value(self, Self::RightUp, "RightUp")
                }),
        )
    }
}

impl ToRow for WireSolidConfiguration {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("wire_solid_configuration_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Undefined, "Undefined")
                        | ui.selectable_value(self, Self::NotSolid, "NotSolid")
                        | ui.selectable_value(self, Self::AllConnections, "AllConnections")
                        | ui.selectable_value(self, Self::ThisTileOnly, "ThisTileOnly")
                        | ui.selectable_value(self, Self::AboveBelowOnly, "AboveBelowOnly")
                        | ui.selectable_value(self, Self::AboveBelowLeft, "AboveBelowLeft")
                        | ui.selectable_value(self, Self::AboveBelowRight, "AboveBelowRight")
                        | ui.selectable_value(self, Self::LeftRightOnly, "LeftRightOnly")
                        | ui.selectable_value(self, Self::LeftOnly, "LeftOnly")
                        | ui.selectable_value(self, Self::LeftRightUp, "LeftRightUp")
                        | ui.selectable_value(self, Self::LeftRightDown, "LeftRightDown")
                        | ui.selectable_value(self, Self::LeftDown, "LeftDown")
                        | ui.selectable_value(self, Self::LeftUp, "LeftUp")
                        | ui.selectable_value(self, Self::RightDown, "RightDown")
                        | ui.selectable_value(self, Self::RightUp, "RightUp")
                        | ui.selectable_value(self, Self::RightOnly, "RightOnly")
                        | ui.selectable_value(self, Self::UpOnly, "UpOnly")
                        | ui.selectable_value(self, Self::DownOnly, "DownOnly")
                }),
        )
    }
}

impl ToGrid for Wire {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.item_type.add_row("itemType", ui);
        self.configuration.add_row("configuration", ui);
        self.solid_configuration.add_row("solidConfiguration", ui);
    }
}

impl InfoUi for Wire {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Wire");
            ui.separator();
            self.add_grid("wire_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Wire {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::CopperWire));
        Ok(())
    }
}

impl ToGrid for CaveTroll {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.dead.add_row("dead", ui);
        self.defend_square_x.add_row("defendSquare.x", ui);
        self.defend_square_y.add_row("defendSquare.y", ui);
        let state = self.state.as_ref();
        let state_str = format!("{:?}", state);
        state_str.as_str().add_row("state", ui);
    }
}

impl InfoUi for CaveTroll {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("CaveTroll");
            ui.separator();
            self.add_grid("cave_troll_grid", ui, context);
        });
    }
}

impl BuildDwMesh for CaveTroll {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::IceChestPlate,
        ));
        Ok(())
    }
}

impl ToRow for RailConfiguration {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("wire_solid_configuration_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Undefined, "Undefined")
                        | ui.selectable_value(self, Self::Flat, "Flat")
                        | ui.selectable_value(self, Self::DiagonalUpLeft, "DiagonalUpLeft")
                        | ui.selectable_value(
                            self,
                            Self::DiagonalHalfUpLeftBot,
                            "DiagonalHalfUpLeftBot",
                        )
                        | ui.selectable_value(
                            self,
                            Self::DiagonalHalfUpLeftTop,
                            "DiagonalHalfUpLeftTop",
                        )
                        | ui.selectable_value(self, Self::DiagonalUpRight, "DiagonalUpRight")
                        | ui.selectable_value(
                            self,
                            Self::DiagonalHalfUpRightBot,
                            "DiagonalHalfUpRightBot",
                        )
                        | ui.selectable_value(
                            self,
                            Self::DiagonalHalfUpRightTop,
                            "DiagonalHalfUpRightTop",
                        )
                        | ui.selectable_value(self, Self::DiagonalHalfFlat, "DiagonalHalfFlat")
                }),
        )
    }
}

impl ToGrid for Rail {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.item_type.add_row("itemType", ui);
        self.configuration.add_row("configuration", ui);
        self.owned_by_station.add_row("ownedByStation", ui);
    }
}

impl InfoUi for Rail {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Rail");
            ui.separator();
            self.add_grid("rail_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Rail {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type));
        Ok(())
    }
}

impl ToGrid for TrainCar {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.engine_is_right.add_row("engineIsRight", ui);
        grid_as_row(
            &mut self.left_car_id,
            "leftCarId",
            "left_car_id_grid",
            ui,
            context,
        );
        grid_as_row(
            &mut self.right_car_id,
            "rightCarId",
            "right_car_id_grid",
            ui,
            context,
        );
        grid_as_row(
            &mut self.engine_car_id,
            "engineCarId",
            "engine_car_id_grid",
            ui,
            context,
        );
    }
}

impl InfoUi for TrainCar {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("TrainCar");
            ui.separator();
            self.add_grid("train_car_grid", ui, context);
        });
    }
}

impl InfoUi for HandCar {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let train_car = self.deref_mut();
        train_car.info(ui, context);
    }
}

impl BuildDwMesh for HandCar {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::RailHandcar,
        ));
        Ok(())
    }
}

impl ToGrid for SteamLocomotive {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.fuel_fraction.add_row("fuelFraction", ui);
        self.going_right.add_row("goingRight", ui);
        self.has_fuel.add_row("hasFuel", ui);
        self.stopped.add_row("stopped", ui);
    }
}

impl InfoUi for SteamLocomotive {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let train_car = self.deref_mut();
        train_car.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("SteamLocomotive");
            ui.separator();
            self.add_grid("steam_locomotive_grid", ui, context);
        });
    }
}

impl BuildDwMesh for SteamLocomotive {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::SteamLocomotive,
        ));
        Ok(())
    }
}

impl ToGrid for FreightCar {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        grid_as_row(
            &mut self.chest,
            "chest",
            "freight_car_chest_grid",
            ui,
            context,
        );
    }
}

impl InfoUi for FreightCar {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let train_car = self.deref_mut();
        train_car.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("FreightCar");
            ui.separator();
            self.add_grid("freight_car_grid", ui, context);
        });
    }
}

impl BuildDwMesh for FreightCar {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::FreightCar));
        Ok(())
    }
}

impl InfoUi for PassengerCar {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let train_car = self.deref_mut();
        train_car.info(ui, context);
    }
}

impl BuildDwMesh for PassengerCar {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::PassengerCar,
        ));
        Ok(())
    }
}

impl ToRow for InteractionObjectType {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("interaction_object_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::InteractionObject, "InteractionObject")
                        | ui.selectable_value(self, Self::Workbench, "Workbench")
                        | ui.selectable_value(self, Self::Chest, "Chest")
                        | ui.selectable_value(self, Self::Bed, "Bed")
                        | ui.selectable_value(self, Self::Sign, "Sign")
                        | ui.selectable_value(self, Self::TradingPost, "TradingPost")
                        | ui.selectable_value(self, Self::TrainStation, "TrainStation")
                        | ui.selectable_value(self, Self::TradePortal, "TradePortal")
                        | ui.selectable_value(self, Self::OwnershipSign, "OwnershipSign")
                        | ui.selectable_value(self, Self::Mirror, "Mirror")
                }),
        )
    }
}

impl ToGrid for InteractionObject {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.interaction_object_type
            .add_row("interactionObjectType", ui);
        self.is_in_use.add_row("isInUse", ui);
        context.flags.rebuild_mesh |= self.flipped.add_row("flipped", ui).changed();
        self.paint_color.add_row("paintColor", ui);
        self.save_time.add_row("saveTime", ui);
        self.owner_name.add_row("ownerName", ui);
    }
}

impl InfoUi for InteractionObject {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("InteractionObject");
            ui.separator();
            self.add_grid("interaction_object_grid", ui, context);
        });
    }
}

impl ToRow for WorkbenchType {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("workbench_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Undefined, "Undefined")
                        | ui.selectable_value(self, Self::BasicPortal, "BasicPortal")
                        | ui.selectable_value(self, Self::Workbench, "Workbench")
                        | ui.selectable_value(self, Self::Campfire, "Campfire")
                        | ui.selectable_value(self, Self::Weave, "Weave")
                        | ui.selectable_value(self, Self::Wood, "Wood")
                        | ui.selectable_value(self, Self::Tool, "Tool")
                        | ui.selectable_value(self, Self::Press, "Press")
                        | ui.selectable_value(self, Self::Kiln, "Kiln")
                        | ui.selectable_value(self, Self::Furnace, "Furnace")
                        | ui.selectable_value(self, Self::Craft, "Craft")
                        | ui.selectable_value(self, Self::Mix, "Mix")
                        | ui.selectable_value(self, Self::Dye, "Dye")
                        | ui.selectable_value(self, Self::PlacedPortal, "PlacedPortal")
                        | ui.selectable_value(self, Self::Metalwork, "Metalwork")
                        | ui.selectable_value(self, Self::SteamGenerator, "SteamGenerator")
                        | ui.selectable_value(self, Self::ElectricKiln, "ElectricKiln")
                        | ui.selectable_value(self, Self::ElectricFurnace, "ElectricFurnace")
                        | ui.selectable_value(
                            self,
                            Self::ElectricMetalworkBench,
                            "ElectricMetalworkBench",
                        )
                        | ui.selectable_value(self, Self::ElectricStove, "ElectricStove")
                        | ui.selectable_value(self, Self::SolarPanel, "SolarPanel")
                        | ui.selectable_value(self, Self::Flywheel, "Flywheel")
                        | ui.selectable_value(self, Self::ArmorBench, "ArmorBench")
                        | ui.selectable_value(self, Self::TrainYard, "TrainYard")
                        | ui.selectable_value(self, Self::Easel, "Easel")
                        | ui.selectable_value(self, Self::Build, "Build")
                        | ui.selectable_value(self, Self::Refinery, "Refinery")
                        | ui.selectable_value(self, Self::ElectricPress, "ElectricPress")
                        | ui.selectable_value(self, Self::CompostBin, "CompostBin")
                        | ui.selectable_value(self, Self::Sluice, "Sluice")
                        | ui.selectable_value(self, Self::EggExtractor, "EggExtractor")
                        | ui.selectable_value(self, Self::PizzaOven, "PizzaOven")
                }),
        )
    }
}

impl ToGrid for Workbench {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.available_electricity
            .add_row("availableElectricity", ui);
        self.craft_progress_count.add_row("craftProgressCount", ui);
        self.fire_spread_timer.add_row("fireSpreadTimer", ui);
        self.fuel_fraction.add_row("fuelFraction", ui);
        self.has_fuel.add_row("hasFuel", ui);
        self.hurry_cost.add_row("hurryCost", ui);
        self.hurry_seconds.add_row("hurrySeconds", ui);
        self.hurry_timer.add_row("hurryTimer", ui);
        self.hurrying.add_row("hurrying", ui);
        self.last_world_time.add_row("lastWorldTime", ui);
        context.flags.rebuild_mesh |= self.level.add_row("level", ui).changed();
        self.selected_index.add_row("selectedIndex", ui);
        context.flags.rebuild_mesh |= self.workbench_type.add_row("workbenchType", ui).changed();
        self.x_scroll.add_row("xScroll", ui);
        grid_as_row(
            &mut self.light_dict,
            "lightDict",
            "light_dict_grid",
            ui,
            context,
        );
    }
}

impl InfoUi for Workbench {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Workbench");
            ui.separator();
            self.add_grid("workbench_grid", ui, context);
        });
    }
}

#[allow(unused)]
struct WorkbenchMeshError {
    workbench_type: WorkbenchType,
    level: u8,
    maximum: u8,
}

fn build_workbench_mesh(
    block_coord: BlockCoord,
    wb: &Workbench,
    builder: &mut DwChunkBufBuilder,
) -> Result<(), WorkbenchMeshError> {
    use BlockUv::*;
    use ImageType::*;
    match wb.workbench_type {
        WorkbenchType::Undefined => {
            builder.add_item(DwItem::from_item_type(wb.float_pos, ItemType::Unknown))
        }
        WorkbenchType::BasicPortal | WorkbenchType::PlacedPortal => {
            builder.add_face(DwFace::new_sprite(
                match wb.level {
                    0 => ImageType::Portal0,
                    1 => ImageType::PortalAmethyst0,
                    2 => ImageType::PortalSapphire0,
                    3 => ImageType::PortalEmerald0,
                    4 => ImageType::PortalRuby0,
                    5 => ImageType::PortalDiamond0,
                    _ => Err(WorkbenchMeshError {
                        workbench_type: wb.workbench_type,
                        level: wb.level,
                        maximum: 6,
                    })?,
                },
                [0.5, 0.0],
                wb.float_pos,
                [1, 2],
                2.0,
            ))
        }
        WorkbenchType::Workbench => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: WorkbenchLevel1Top,
                    side: WorkbenchLevel1,
                },
                1 => TopSide {
                    top: WorkbenchLevel2Top,
                    side: WorkbenchLevel2,
                },
                2 => TopSide {
                    top: WorkbenchLevel3Top,
                    side: WorkbenchLevel3,
                },
                3 => TopSide {
                    top: WorkbenchLevel4Top,
                    side: WorkbenchLevel4,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 4,
                })?,
            },
        )),
        WorkbenchType::Campfire => builder.add_face(DwFace::new_sprite(
            ImageType::Campfire0,
            [0.5, 0.0],
            wb.float_pos,
            [1, 1],
            2.0,
        )),
        WorkbenchType::Weave => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: WorkbenchWeave1Top,
                    side: WorkbenchWeave1,
                },
                1 => TopSide {
                    top: WorkbenchWeave2Top,
                    side: WorkbenchWeave2,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 2,
                })?,
            },
        )),
        WorkbenchType::Wood => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: WorkbenchWood1Top,
                side: WorkbenchWood1,
            },
        )),
        WorkbenchType::Tool => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: WorkbenchTool1Top,
                    side: WorkbenchTool1,
                },
                1 => TopSide {
                    top: WorkbenchTool2Top,
                    side: WorkbenchTool2,
                },
                2 => TopSide {
                    top: WorkbenchTool3Top,
                    side: WorkbenchTool3,
                },
                3 => TopSide {
                    top: WorkbenchTool4Top,
                    side: WorkbenchTool4,
                },
                4 => TopSide {
                    top: WorkbenchTool5Top,
                    side: WorkbenchTool5,
                },
                5 => TopSide {
                    top: WorkbenchTool6Top,
                    side: WorkbenchTool6,
                },
                6 => TopSide {
                    top: WorkbenchTool7Top,
                    side: WorkbenchTool7,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 7,
                })?,
            },
        )),
        WorkbenchType::Press => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: WorkbenchPress1Top,
                    side: WorkbenchPress1,
                },
                1 => TopSide {
                    top: WorkbenchPress2Top,
                    side: WorkbenchPress2,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 2,
                })?,
            },
        )),
        WorkbenchType::Kiln => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: KilnTop,
                side: Kiln,
            },
        )),
        WorkbenchType::Furnace => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: Furnace1Top,
                    side: Furnace1,
                },
                1 => TopSide {
                    top: Furnace2Top,
                    side: Furnace2,
                },
                2 => TopSide {
                    top: Furnace3Top,
                    side: Furnace3,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 3,
                })?,
            },
        )),
        WorkbenchType::Craft => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: CraftBenchLevel1Top,
                    side: CraftBenchLevel1,
                },
                1 => TopSide {
                    top: CraftBenchLevel2Top,
                    side: CraftBenchLevel2,
                },
                2 => TopSide {
                    top: CraftBenchLevel3Top,
                    side: CraftBenchLevel3,
                },
                3 => TopSide {
                    top: CraftBenchLevel4Top,
                    side: CraftBenchLevel4,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 4,
                })?,
            },
        )),
        WorkbenchType::Mix => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: MixBenchLevel1Top,
                side: MixBenchLevel1,
            },
        )),
        WorkbenchType::Dye => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: DyeBenchLevel1Top,
                side: DyeBenchLevel1,
            },
        )),
        WorkbenchType::Metalwork => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: MetalworkBenchLevel1Top,
                    side: MetalworkBenchLevel1,
                },
                1 => TopSide {
                    top: MetalworkBenchLevel2Top,
                    side: MetalworkBenchLevel2,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 2,
                })?,
            },
        )),
        WorkbenchType::SteamGenerator => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: SteamGeneratorTop,
                side: SteamGenerator,
            },
        )),
        WorkbenchType::ElectricKiln => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: ElectricKilnTop,
                side: ElectricKiln,
            },
        )),
        WorkbenchType::ElectricFurnace => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: ElectricFurnaceTop,
                side: ElectricFurnace,
            },
        )),
        WorkbenchType::ElectricMetalworkBench => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: ElectricMetalworkBenchTop,
                side: ElectricMetalworkBench,
            },
        )),
        WorkbenchType::ElectricStove => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: ElectricStoveTop,
                side: ElectricStove,
            },
        )),
        WorkbenchType::SolarPanel => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: SolarPanelTop,
                side: SolarPanel,
            },
        )),
        WorkbenchType::Flywheel => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: FlywheelTop,
                side: Flywheel,
            },
        )),
        WorkbenchType::ArmorBench => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: ArmorBenchLevel1Top,
                    side: ArmorBenchLevel1,
                },
                1 => TopSide {
                    top: ArmorBenchLevel2Top,
                    side: ArmorBenchLevel2,
                },
                2 => TopSide {
                    top: ArmorBenchLevel3Top,
                    side: ArmorBenchLevel3,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 3,
                })?,
            },
        )),
        WorkbenchType::TrainYard => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: TrainYardTop,
                side: TrainYard,
            },
        )),
        WorkbenchType::Easel => {
            builder.add_item(DwItem::from_item_type(wb.float_pos, ItemType::Easel))
        }
        WorkbenchType::Build => builder.add_block(DwBlock::new(
            block_coord,
            match wb.level {
                0 => TopSide {
                    top: BuildersBenchLevel1Top,
                    side: BuildersBenchLevel1,
                },
                1 => TopSide {
                    top: BuildersBenchLevel2Top,
                    side: BuildersBenchLevel2,
                },
                _ => Err(WorkbenchMeshError {
                    workbench_type: wb.workbench_type,
                    level: wb.level,
                    maximum: 2,
                })?,
            },
        )),
        WorkbenchType::Refinery => {
            builder.add_item(DwItem::from_item_type(wb.float_pos, ItemType::Refinery))
        }
        WorkbenchType::ElectricPress => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: ElectricPressTop,
                side: ElectricPress,
            },
        )),
        WorkbenchType::CompostBin => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: CompostBinTop,
                side: CompostBin,
            },
        )),
        WorkbenchType::Sluice => builder.add_item(DwItem::from_item_type(
            wb.float_pos,
            ItemType::ElectricSluice,
        )),
        WorkbenchType::EggExtractor => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: EggExtractorTop,
                side: EggExtractor,
            },
        )),
        WorkbenchType::PizzaOven => builder.add_block(DwBlock::new(
            block_coord,
            TopSide {
                top: PizzaOvenTop,
                side: PizzaOven,
            },
        )),
    };
    Ok(())
}

impl BuildDwMesh for Workbench {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity {
        items: 0,
        quads: CUBE_NUM_FACES,
    });

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        let block_coord = BlockCoord::new(self.pos_x, self.pos_y).context(CoordOutOfBoundSnafu)?;
        if build_workbench_mesh(block_coord, self, builder).is_err() {
            builder.add_block(DwBlock::new(
                block_coord,
                BlockUv::TopSide {
                    top: ImageType::WorkbenchLevel1Top,
                    side: ImageType::WorkbenchLevel1,
                },
            ));
        }
        Ok(())
    }
}

fn toggle_selected_index(
    ui: &mut egui::Ui,
    selected_idx_id: egui::Id,
    hovered_idx: Option<usize>,
    response: &egui::Response,
) -> Option<usize> {
    let mut selected_idx: Option<usize> =
        ui.data_mut(|d| d.get_temp::<Option<usize>>(selected_idx_id).flatten());
    if response.clicked() {
        // toggle
        if selected_idx == hovered_idx {
            selected_idx = None;
        } else {
            selected_idx = hovered_idx;
        }
    }
    ui.data_mut(|d| d.insert_temp(selected_idx_id, selected_idx));
    selected_idx
}

fn paint_item_grid(
    id: egui::Id,
    instances: ItemGridInstances,
    size: (usize, usize),
    ui: &mut egui::Ui,
) -> Option<usize> {
    let scroll_id = id.with("scroll_offset");
    let selected_idx_id = id.with("selected_idx");

    let (num_col, num_row) = size;
    let size = egui::Vec2::new(COL_PX * num_col as f32, ROW_PX * num_row as f32);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::all());
    let rect = rect.intersect(ui.ctx().content_rect());
    let HandleItemGridDragResult {
        hovered_idx,
        viewport,
    } = handle_item_grid_drag(ui, scroll_id, size, rect, num_col, num_row, &response);

    let selected_idx = toggle_selected_index(ui, selected_idx_id, hovered_idx, &response);

    ui.painter().add(egui_wgpu::Callback::new_paint_callback(
        rect,
        ItemGridCallback {
            hovered_index: hovered_idx.map(|i| i as u32),
            selected_index: selected_idx.map(|i| i as u32),
            viewport,
            pixels_per_point: ui.pixels_per_point(),
            id: ui.id(),
            instances,
        },
    ));

    selected_idx
}

fn slots_to_item_instances<'a, I: Iterator<Item = &'a Slot>>(
    slots: I,
    num_col: usize,
) -> Vec<DwItemInstanceRaw> {
    slots
        .enumerate()
        .map(|(i, slot)| {
            let col = (i % num_col) as u32;
            let row = (i / num_col) as u32;

            if let Some(first_item) = slot.first()
                && let Ok(dw_item) = DwItem::from_item([col, row].map(|v| v as f32), first_item)
            {
                dw_item.grid_instance(i as u32)
            } else {
                DwItemInstanceRaw::empty(col, row, i as u32)
            }
        })
        .collect()
}

fn paint_slots(
    id: egui::Id,
    slots: &mut [Slot],
    size: (usize, usize),
    ui: &mut egui::Ui,
    context: &mut DwUiContext,
) {
    let (num_col, _) = size;
    let instances = slots_to_item_instances(slots.iter(), num_col);
    let selected_idx = paint_item_grid(id, ItemGridInstances::Custom { instances }, size, ui);
    if let Some(idx) = selected_idx
        && let Some(slot) = slots.get_mut(idx)
    {
        let items = slot.deref_mut();
        items.add_grid(id.with("selected_slot_items_grid"), ui, context);
    }
}

impl ToGrid for AnyDynamicObject {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.vertical(|ui| {
            let current_variant_name: &'static str = (self as &Self).into();

            egui::ComboBox::from_id_salt("dyn_obj_combo")
                .selected_text(current_variant_name)
                .show_ui(ui, |ui| {
                    let mut changed = false;

                    let mut selectable_variant =
                        |ui: &mut egui::Ui,
                         name: &str,
                         is_selected: bool,
                         new_variant: fn() -> AnyDynamicObject,
                         dyn_obj: &mut AnyDynamicObject| {
                            if ui.selectable_label(is_selected, name).clicked() {
                                *dyn_obj = new_variant();
                                changed = true;
                            }
                        };

                    selectable_variant(
                        ui,
                        "Dodo",
                        matches!(self, AnyDynamicObject::Dodo(_)),
                        || AnyDynamicObject::Dodo(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Ladder",
                        matches!(self, AnyDynamicObject::Ladder(_)),
                        || AnyDynamicObject::Ladder(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Door",
                        matches!(self, AnyDynamicObject::Door(_)),
                        || AnyDynamicObject::Door(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Bed",
                        matches!(self, AnyDynamicObject::Bed(_)),
                        || AnyDynamicObject::Bed(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "DropBear",
                        matches!(self, AnyDynamicObject::DropBear(_)),
                        || AnyDynamicObject::DropBear(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Donkey",
                        matches!(self, AnyDynamicObject::Donkey(_)),
                        || AnyDynamicObject::Donkey(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Egg",
                        matches!(self, AnyDynamicObject::Egg(_)),
                        || AnyDynamicObject::Egg(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "ClownFish",
                        matches!(self, AnyDynamicObject::ClownFish(_)),
                        || AnyDynamicObject::ClownFish(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Shark",
                        matches!(self, AnyDynamicObject::Shark(_)),
                        || AnyDynamicObject::Shark(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "HandCar",
                        matches!(self, AnyDynamicObject::HandCar(_)),
                        || AnyDynamicObject::HandCar(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "SteamLocomotive",
                        matches!(self, AnyDynamicObject::SteamLocomotive(_)),
                        || AnyDynamicObject::SteamLocomotive(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "FreightCar",
                        matches!(self, AnyDynamicObject::FreightCar(_)),
                        || AnyDynamicObject::FreightCar(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "PassengerCar",
                        matches!(self, AnyDynamicObject::PassengerCar(_)),
                        || AnyDynamicObject::PassengerCar(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Workbench",
                        matches!(self, AnyDynamicObject::Workbench(_)),
                        || AnyDynamicObject::Workbench(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Chest",
                        matches!(self, AnyDynamicObject::Chest(_)),
                        || AnyDynamicObject::Chest(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Sign",
                        matches!(self, AnyDynamicObject::Sign(_)),
                        || AnyDynamicObject::Sign(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "TradingPost",
                        matches!(self, AnyDynamicObject::TradingPost(_)),
                        || AnyDynamicObject::TradingPost(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "TrainStation",
                        matches!(self, AnyDynamicObject::TrainStation(_)),
                        || AnyDynamicObject::TrainStation(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "TradePortal",
                        matches!(self, AnyDynamicObject::TradePortal(_)),
                        || AnyDynamicObject::TradePortal(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Scorpion",
                        matches!(self, AnyDynamicObject::Scorpion(_)),
                        || AnyDynamicObject::Scorpion(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Painting",
                        matches!(self, AnyDynamicObject::Painting(_)),
                        || AnyDynamicObject::Painting(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Column",
                        matches!(self, AnyDynamicObject::Column(_)),
                        || AnyDynamicObject::Column(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Stairs",
                        matches!(self, AnyDynamicObject::Stairs(_)),
                        || AnyDynamicObject::Stairs(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "ElevatorMotor",
                        matches!(self, AnyDynamicObject::ElevatorMotor(_)),
                        || AnyDynamicObject::ElevatorMotor(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "ElevatorShaft",
                        matches!(self, AnyDynamicObject::ElevatorShaft(_)),
                        || AnyDynamicObject::ElevatorShaft(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "OwnershipSign",
                        matches!(self, AnyDynamicObject::OwnershipSign(_)),
                        || AnyDynamicObject::OwnershipSign(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Yak",
                        matches!(self, AnyDynamicObject::Yak(_)),
                        || AnyDynamicObject::Yak(Box::default()),
                        self,
                    );
                    selectable_variant(
                        ui,
                        "Mirror",
                        matches!(self, AnyDynamicObject::Mirror(_)),
                        || AnyDynamicObject::Mirror(Box::default()),
                        self,
                    );

                    context.flags.rebuild_mesh |= changed;
                });

            ui.horizontal(|ui| match self {
                AnyDynamicObject::Dodo(dodo) => {
                    dodo.add_grid("dodo_grid", ui, context);
                }
                AnyDynamicObject::Torch(torch) => {
                    torch.add_grid("torch_grid", ui, context);
                }
                AnyDynamicObject::Ladder(ladder) => {
                    ladder.add_grid("ladder_grid", ui, context);
                }
                AnyDynamicObject::Door(door) => {
                    door.add_grid("door_grid", ui, context);
                }
                AnyDynamicObject::Bed(bed) => {
                    bed.add_grid("bed_grid", ui, context);
                }
                AnyDynamicObject::DropBear(dropbear) => {
                    dropbear.add_grid("dropbear_grid", ui, context);
                }
                AnyDynamicObject::Donkey(donkey) => {
                    donkey.add_grid("donkey_grid", ui, context);
                }
                AnyDynamicObject::Egg(egg) => {
                    egg.add_grid("egg_grid", ui, context);
                }
                AnyDynamicObject::ClownFish(clown_fish) => {
                    clown_fish.add_grid("clown_fish_grid", ui, context);
                }
                AnyDynamicObject::Shark(shark) => {
                    shark.add_grid("shark_grid", ui, context);
                }
                AnyDynamicObject::HandCar(hand_car) => {
                    hand_car.add_grid("hand_car_grid", ui, context);
                }
                AnyDynamicObject::SteamLocomotive(locomotive) => {
                    locomotive.add_grid("steam_locomotive_grid", ui, context);
                }
                AnyDynamicObject::FreightCar(freight_car) => {
                    freight_car.add_grid("freight_car_grid", ui, context);
                }
                AnyDynamicObject::PassengerCar(passenger_car) => {
                    passenger_car.add_grid("passenger_car_grid", ui, context);
                }
                AnyDynamicObject::Workbench(workbench) => {
                    workbench.add_grid("workbench_grid", ui, context);
                }
                AnyDynamicObject::Chest(chest) => {
                    chest.add_grid("chest_grid", ui, context);
                }
                AnyDynamicObject::Sign(sign) => {
                    sign.add_grid("sign_grid", ui, context);
                }
                AnyDynamicObject::TradingPost(trading_post) => {
                    trading_post.add_grid("trading_post_grid", ui, context);
                }
                AnyDynamicObject::TrainStation(train_station) => {
                    train_station.add_grid("train_station_grid", ui, context);
                }
                AnyDynamicObject::TradePortal(trade_portal) => {
                    trade_portal.add_grid("trade_portal_grid", ui, context);
                }
                AnyDynamicObject::Scorpion(scorpion) => {
                    scorpion.add_grid("scorpion_grid", ui, context);
                }
                AnyDynamicObject::Painting(painting) => {
                    painting.add_grid("painting_grid", ui, context);
                }
                AnyDynamicObject::Column(column) => {
                    column.add_grid("column_grid", ui, context);
                }
                AnyDynamicObject::Stairs(stairs) => {
                    stairs.add_grid("stairs_grid", ui, context);
                }
                AnyDynamicObject::ElevatorMotor(elevator_motor) => {
                    elevator_motor.add_grid("elevator_motor_grid", ui, context);
                }
                AnyDynamicObject::ElevatorShaft(elevator_shaft) => {
                    elevator_shaft.add_grid("elevator_shaft_grid", ui, context);
                }
                AnyDynamicObject::OwnershipSign(ownership_sign) => {
                    ownership_sign.add_grid("ownership_sign_grid", ui, context);
                }
                AnyDynamicObject::Yak(yak) => {
                    yak.add_grid("yak_grid", ui, context);
                }
                AnyDynamicObject::Mirror(mirror) => {
                    mirror.add_grid("mirror_grid", ui, context);
                }
            });
        });
    }
}

impl InfoUi for AnyDynamicObject {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.add_grid("any_dynamic_object_grid", ui, context);
    }
}

impl<const N: usize> ToGrid for Slots<N> {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.vertical(|ui| {
            paint_slots(
                ui.id().with("sub_item_item_grid"),
                self.as_mut_slice(),
                (N, 1usize),
                ui,
                context,
            )
        });
    }
}

impl ToGrid for Item {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.type_id.add_row("typeId", ui);
        let item_type = self.item_type();
        match item_type {
            Ok(mut item_type) => {
                if item_type.add_row("itemType", ui).changed() {
                    self.set_item_type(item_type);
                }
            }
            Err(e) => {
                ui.weak(e.to_string());
                ui.end_row();
            }
        }
        self.data_a.add_row("dataA", ui);
        self.data_b.add_row("dataB", ui);
        self.selected_sub_item_index
            .add_row("selectedSubItemIndex", ui);

        grid_as_row(
            &mut self.sub_items,
            "subItems",
            "sub_item_item_grid",
            ui,
            context,
        );
        grid_as_row(
            &mut self.dynamic_object,
            "dynamicObject",
            "any_dyn_obj_grid",
            ui,
            context,
        );
    }
}

impl ToGrid for Chest {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.label("slots");
        ui.vertical(|ui| {
            if let Some((num_col, num_row, slots)) = match &mut self.slots {
                ChestSlots::Standard(slots)
                | ChestSlots::Safe(slots)
                | ChestSlots::Gold(slots)
                | ChestSlots::Feeder(slots) => Some((4, 4, slots.as_mut_slice())),
                ChestSlots::Shelf { slots, .. } | ChestSlots::Cabinet { slots, .. } => {
                    Some((2, 2, slots.as_mut_slice()))
                }
                ChestSlots::Portal => None,
            } {
                paint_slots(
                    ui.id().with("chest_slots_item_grid"),
                    slots,
                    (num_col, num_row),
                    ui,
                    context,
                );
            } else {
                ui.weak("Portal chest has no owned slots");
            }
        });
        ui.end_row();
    }
}

impl InfoUi for Chest {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Chest");
            ui.separator();
            self.add_grid("chest_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Chest {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity {
        items: 0,
        quads: CUBE_NUM_FACES,
    });

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        use BlockUv::*;
        use ImageType::*;
        let block_coord = BlockCoord::new(self.pos_x, self.pos_y).context(CoordOutOfBoundSnafu)?;
        match self.slots.chest_type() {
            ChestType::Standard => builder.add_block(DwBlock::new(
                block_coord,
                TopSide {
                    top: ChestTop,
                    side: Chest,
                },
            )),
            ChestType::Safe => builder.add_block(DwBlock::new(
                block_coord,
                TopSide {
                    top: SafeTop,
                    side: Safe,
                },
            )),
            ChestType::Shelf => {
                builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Shelf))
            }
            ChestType::Gold => builder.add_block(DwBlock::new(
                block_coord,
                TopSide {
                    top: ChestGoldTop,
                    side: ChestGold,
                },
            )),
            ChestType::Portal => builder.add_block(DwBlock::new(
                block_coord,
                TopSide {
                    top: ChestPortalTop,
                    side: ChestPortal,
                },
            )),
            ChestType::Cabinet => builder.add_item(DwItem::from_item_type(
                self.float_pos,
                ItemType::DisplayCabinet,
            )),
            ChestType::Feeder => builder.add_block(DwBlock::new(
                block_coord,
                TopSide {
                    top: ChestFeederTop,
                    side: ChestFeeder,
                },
            )),
        };
        Ok(())
    }
}

impl ToRow for SignConnectionType {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("sign_connection_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::None, "None")
                        | ui.selectable_value(self, Self::GroundDouble, "GroundDouble")
                        | ui.selectable_value(self, Self::GroundSingle, "GroundSingle")
                        | ui.selectable_value(self, Self::Front, "Front")
                        | ui.selectable_value(self, Self::Side, "Side")
                        | ui.selectable_value(self, Self::Up, "Up")
                }),
        )
    }
}

impl ToGrid for Sign {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.text.add_row("text", ui);
        context.flags.rebuild_mesh |= self.connection_type.add_row("connectionType", ui).changed();
        self.offset_type.add_row("offsetType", ui);
    }
}

impl InfoUi for Sign {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Sign");
            ui.separator();
            self.add_grid("sign_grid", ui, context);
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sign(
    float_pos: [f32; 2],
    flipped: bool,
    ground_double: ImageType,
    ground_single: ImageType,
    sign: ImageType,
    sign_hang: ImageType,
    connection_type: SignConnectionType,
    builder: &mut DwChunkBufBuilder,
) {
    let z = 3.0;
    match connection_type {
        SignConnectionType::None => {}
        SignConnectionType::GroundDouble => {
            builder.add_face(DwFace::new_sprite(
                ground_double,
                [1.0, 0.0],
                float_pos,
                [2, 1],
                z,
            ));
        }
        SignConnectionType::GroundSingle => {
            builder.add_face(DwFace::new_sprite(
                ground_single,
                [1.0, 0.0],
                float_pos,
                [2, 1],
                z,
            ));
        }
        SignConnectionType::Front => {
            builder.add_face(DwFace::new_sprite(sign, [1.0, 0.0], float_pos, [2, 1], z));
        }
        SignConnectionType::Side => {
            let mut face = DwFace::new_sprite(
                sign_hang,
                [if flipped { 1.5 } else { 0.5 }, 0.0],
                float_pos,
                [2, 2],
                z,
            );
            if !flipped {
                face.mirror_uv_h();
            }
            builder.add_face(face);
        }
        SignConnectionType::Up => {
            let mut face = DwFace::new_sprite(
                sign_hang,
                [if flipped { 1.5 } else { 0.5 }, 0.0],
                float_pos,
                [2, 1],
                z,
            );
            if !flipped {
                face.mirror_uv_h();
            }
            builder.add_face(face);
        }
    }
}

impl BuildDwMesh for Sign {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        draw_sign(
            self.float_pos,
            self.flipped,
            ImageType::SignGroundDouble,
            ImageType::SignGroundSingle,
            ImageType::Sign,
            ImageType::SignHang,
            self.connection_type,
            builder,
        );
        Ok(())
    }
}

impl ToGrid for TradingPost {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.coin_count.add_row("coinCount", ui);
        self.price_tier.add_row("priceTier", ui);
        let sell_slot_str = format!("{:?}", self.sell_slot);
        sell_slot_str.as_str().add_row("sellSlot", ui);
        self.seller_client_name.add_row("sellerClientName", ui);
    }
}

impl InfoUi for TradingPost {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("TradingPost");
            ui.separator();
            self.add_grid("trading_post_grid", ui, context);
        });
    }
}

impl BuildDwMesh for TradingPost {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);
    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Shop));
        Ok(())
    }
}

impl ToGrid for TrainStation {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.text.add_row("text", ui);
    }
}

impl InfoUi for TrainStation {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("TrainStation");
            ui.separator();
            self.add_grid("train_station_grid", ui, context);
        });
    }
}

impl BuildDwMesh for TrainStation {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(
            self.float_pos,
            ItemType::TrainStation,
        ));
        Ok(())
    }
}

impl ToGrid for TradePortal {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.level.add_row("level", ui);
        let local_price_offsets_str = format!("{:?}", self.local_price_offsets);
        local_price_offsets_str
            .as_str()
            .add_row("localPriceOffsets", ui);
        grid_as_row_no_push_id(
            &mut self.light_dict,
            "lightDict",
            "light_dict_grid",
            ui,
            context,
        );
    }
}

impl InfoUi for TradePortal {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("TradePortal");
            ui.separator();
            self.add_grid("trade_portal_grid", ui, context);
        });
    }
}

impl BuildDwMesh for TradePortal {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            ImageType::TradePortal0,
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl InfoUi for Scorpion {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);
    }
}

impl BuildDwMesh for Scorpion {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::Poison));
        Ok(())
    }
}

impl ToGrid for Painting {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.has_verified_image_data
            .add_row("hasVerifiedImageData", ui);
        let preview = format!("{} bytes", self.output_image_data.as_ref().len());
        preview.as_str().add_row("previewImageData", ui);
        self.item_type.add_row("itemType", ui);
    }
}

impl InfoUi for Painting {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("painting");
            ui.separator();
            self.add_grid("painting_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Painting {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type));
        Ok(())
    }
}

impl ToRow for ColumnConfiguration {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("sign_connection_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Undefined, "Undefined")
                        | ui.selectable_value(self, Self::NoPlinth, "NoPlinth")
                        | ui.selectable_value(self, Self::PlinthBelow, "PlinthBelow")
                        | ui.selectable_value(self, Self::PlinthAbove, "PlinthAbove")
                        | ui.selectable_value(
                            self,
                            Self::PlinthAboveAndBelow,
                            "PlinthAboveAndBelow",
                        )
                }),
        )
    }
}

impl ToGrid for Column {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.item_type.add_row("itemType", ui);
        self.paint_color.add_row("paintColor", ui);
        self.configuration.add_row("configuration", ui);
    }
}

impl InfoUi for Column {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Column");
            ui.separator();
            self.add_grid("column_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Column {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type));
        Ok(())
    }
}

impl ToRow for StairsConfiguration {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("sign_connection_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Undefined, "Undefined")
                        | ui.selectable_value(self, Self::HighRightSolid, "HighRightSolid")
                        | ui.selectable_value(self, Self::HighLeftSolid, "HighLeftSolid")
                        | ui.selectable_value(self, Self::HighRightFloating, "HighRightFloating")
                        | ui.selectable_value(self, Self::HighLeftFloating, "HighLeftFloating")
                }),
        )
    }
}

impl ToGrid for Stairs {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.item_type.add_row("itemType", ui);
        self.paint_color.add_row("paintColor", ui);
        self.configuration.add_row("configuration", ui);
    }
}

impl InfoUi for Stairs {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Stairs");
            ui.separator();
            self.add_grid("stairs_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Stairs {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, self.item_type));
        Ok(())
    }
}

impl ToGrid for ElevatorMotor {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.item_type.add_row("itemType", ui);
        self.available_electricity
            .add_row("availableElectricity", ui);
        self.min_y.add_row("minY", ui);
        self.max_y.add_row("maxY", ui);
    }
}

impl InfoUi for ElevatorMotor {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("ElevatorMotor");
            ui.separator();
            self.add_grid("elevator_motor_grid", ui, context);
        });
    }
}

impl BuildDwMesh for ElevatorMotor {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity {
        quads: CUBE_NUM_FACES,
        items: 0,
    });
    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_block(DwBlock::new(
            BlockCoord::new(self.pos_x, self.pos_y).context(CoordOutOfBoundSnafu)?,
            BlockUv::All(ImageType::ElevatorMotor),
        ));
        Ok(())
    }
}

impl ToGrid for ElevatorShaft {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.item_type.add_row("itemType", ui);
        self.last_known_motor_pos_x
            .add_row("lastKnownMotorPos.x", ui);
        self.last_known_motor_pos_y
            .add_row("lastKnownMotorPos.y", ui);
        self.paint_color.add_row("paintColor", ui);
    }
}

impl InfoUi for ElevatorShaft {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("ElevatorShaft");
            ui.separator();
            self.add_grid("elevator_shaft_grid", ui, context);
        });
    }
}

impl BuildDwMesh for ElevatorShaft {
    // no up and down face
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity { items: 0, quads: 4 });

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        let [x, y] = self.float_pos;
        builder.add_face(DwFace::from_tile_map(
            ImageType::ElevatorShaft,
            FaceDirection::Left,
            [x - 0.5, y, 1.0],
            [1, 1],
        ));
        builder.add_face(DwFace::from_tile_map(
            ImageType::ElevatorShaft,
            FaceDirection::Right,
            [x + 0.5, y, 1.0],
            [1, 1],
        ));
        builder.add_face(DwFace::from_tile_map(
            ImageType::SteelBlock,
            FaceDirection::Front,
            [x - 0.5, y, 1.0],
            [1, 1],
        ));
        builder.add_face(DwFace::from_tile_map(
            ImageType::ElevatorShaft,
            FaceDirection::Front,
            [x - 0.5, y, 2.0],
            [1, 1],
        ));
        Ok(())
    }
}

impl ToRow for TreeType {
    fn to_row(&mut self, ui: &mut egui::Ui) -> egui::Response {
        wrap_combo_box_resp(
            egui::ComboBox::from_id_salt("tree_type_combo_box")
                .selected_text(format!("{:?}", self))
                .show_ui(ui, |ui| {
                    ui.selectable_value(self, Self::Nothing, "Nothing")
                        | ui.selectable_value(self, Self::Apple, "Apple")
                        | ui.selectable_value(self, Self::Mango, "Mango")
                        | ui.selectable_value(self, Self::Maple, "Maple")
                        | ui.selectable_value(self, Self::Pine, "Pine")
                        | ui.selectable_value(self, Self::Cactus, "Cactus")
                        | ui.selectable_value(self, Self::Coconut, "Coconut")
                        | ui.selectable_value(self, Self::Orange, "Orange")
                        | ui.selectable_value(self, Self::Cherry, "Cherry")
                        | ui.selectable_value(self, Self::Coffee, "Coffee")
                        | ui.selectable_value(self, Self::Lime, "Lime")
                        | ui.selectable_value(self, Self::Amethyst, "Amethyst")
                        | ui.selectable_value(self, Self::Sapphire, "Sapphire")
                        | ui.selectable_value(self, Self::Emerald, "Emerald")
                        | ui.selectable_value(self, Self::Ruby, "Ruby")
                        | ui.selectable_value(self, Self::Diamond, "Diamond")
                }),
        )
    }
}

impl ToGrid for GemTree {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        context.flags.rebuild_mesh |= self.gem_tree_type.add_row("gemTreeType", ui).changed();
        self.fruit_year.add_row("fruitYear", ui);
    }
}

impl InfoUi for GemTree {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("GemTree");
            ui.separator();
            self.add_grid("gem_tree_grid", ui, context);
        });
    }
}

impl BuildDwMesh for GemTree {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        let item_type = match self.gem_tree_type {
            TreeType::Amethyst => ItemType::Amethyst,
            TreeType::Sapphire => ItemType::Sapphire,
            TreeType::Emerald => ItemType::Emerald,
            TreeType::Ruby => ItemType::Ruby,
            TreeType::Diamond => ItemType::Diamond,
            _ => ItemType::Unknown,
        };
        builder.add_item(DwItem::from_item_type(self.float_pos, item_type));
        Ok(())
    }
}

impl ToGrid for VinePlant {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        self.growth_timer.add_row("growthTimer", ui);
        context.flags.rebuild_mesh |= self
            .number_of_occupied_tiles_below
            .add_row("numberOfOccupiedTilesBelow", ui)
            .changed();
    }
}

impl InfoUi for VinePlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("GemTree");
            ui.separator();
            self.add_grid("gem_tree_grid", ui, context);
        });
    }
}

impl BuildDwMesh for VinePlant {
    fn capacity(&self) -> DwCapacity {
        let len = self.number_of_occupied_tiles_below as usize + 1;
        DwCapacity {
            items: 0,
            quads: if len <= 1 { len } else { (len + 3) / 2 },
        }
    }

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        let len = self.number_of_occupied_tiles_below + 1;
        let [x, mut y] = self.float_pos;
        match len {
            0 => {}
            1 => {
                builder.add_face(DwFace::new_sprite(
                    ImageType::VinePlantBottom,
                    [0.5, 0.0],
                    [x, y],
                    [1, 1],
                    3.0,
                ));
            }
            mut len => {
                builder.add_face(DwFace::new_sprite(
                    ImageType::VinePlantTop,
                    [0.5, 0.0],
                    [x, y],
                    [1, 1],
                    3.0,
                ));
                y -= 1.0;
                len -= 1;
                while len >= 3 {
                    builder.add_face(DwFace::new_sprite(
                        ImageType::VinePlant,
                        [0.5, 1.0],
                        [x, y],
                        [1, 2],
                        3.0,
                    ));
                    y -= 2.0;
                    len -= 2;
                }
                if len == 2 {
                    builder.add_face(DwFace::new_sprite(
                        ImageType::VinePlantOddLen,
                        [0.5, 0.0],
                        [x, y],
                        [1, 1],
                        3.0,
                    ));
                    y -= 1.0;
                }
                builder.add_face(DwFace::new_sprite(
                    ImageType::VinePlantBottom,
                    [0.5, 0.0],
                    [x, y],
                    [1, 1],
                    3.0,
                ));
            }
        }

        Ok(())
    }
}

impl ToGrid for TulipPlant {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.color_genes.add_row("colorGenes", ui);
        self.mate_color_genes.add_row("mateColorGenes", ui);
        self.mix_genes.add_row("mixGenes", ui);
    }
}

impl InfoUi for TulipPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let tree = self.deref_mut();
        tree.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("TulipPlant");
            ui.separator();
            self.add_grid("tulip_plant_grid", ui, context);
        });
    }
}

impl BuildDwMesh for TulipPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::TulipPlantMature
            } else {
                ImageType::TulipPlantSprout
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 1],
            2.0,
        ));
        Ok(())
    }
}

impl ToGrid for OwnershipSign {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.land_owner_id.add_row("landOwnerId", ui);
        self.land_owner_name.add_row("landOwnerName", ui);
        self.w.add_row("width", ui);
        self.h.add_row("height", ui);
    }
}

impl InfoUi for OwnershipSign {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let sign = self.deref_mut();
        sign.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("OwnershipSign");
            ui.separator();
            self.add_grid("ownership_sign_grid", ui, context);
        });
    }
}

impl BuildDwMesh for OwnershipSign {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        draw_sign(
            self.float_pos,
            self.flipped,
            ImageType::OwnershipSignGroundDouble,
            ImageType::OwnershipSignGroundSingle,
            ImageType::OwnershipSign,
            ImageType::OwnershipSignHang,
            self.connection_type,
            builder,
        );
        Ok(())
    }
}

impl InfoUi for WheatPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);
    }
}

impl BuildDwMesh for WheatPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::WheatPlantFlower
            } else {
                ImageType::WheatPlant
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl InfoUi for TomatoPlant {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let normal_plant = self.deref_mut();
        normal_plant.info(ui, context);
    }
}

impl BuildDwMesh for TomatoPlant {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            if self.flowering {
                ImageType::TomatoPlantFlower
            } else {
                ImageType::TomatoPlant
            },
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

impl ToGrid for Yak {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.hair.add_row("hair", ui);
        self.milk.add_row("milk", ui);
    }
}

impl InfoUi for Yak {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let animal = self.deref_mut();
        animal.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Yak");
            ui.separator();
            self.add_grid("yak_grid", ui, context);
        });
    }
}

impl BuildDwMesh for Yak {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::ITEM);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_item(DwItem::from_item_type(self.float_pos, ItemType::YakHorn));
        Ok(())
    }
}

impl InfoUi for Mirror {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);
    }
}

impl BuildDwMesh for Mirror {
    const STATIC_CAPACITY: Option<DwCapacity> = Some(DwCapacity::QUAD);

    fn build_dw_mesh(&self, builder: &mut DwChunkBufBuilder) -> Result<(), BuildDwMeshError> {
        builder.add_face(DwFace::new_sprite(
            ImageType::Mirror,
            [0.5, 0.0],
            self.float_pos,
            [1, 2],
            2.0,
        ));
        Ok(())
    }
}

pub(crate) fn block_type_drop_menu(ui: &mut egui::Ui, b: &mut BlockType) -> egui::Response {
    use BlockType::*;
    wrap_combo_box_resp(
        egui::ComboBox::from_id_salt(ui.id().with("block_type_combo_box"))
            .selected_text(format!("{:?}", b))
            .show_ui(ui, |ui| {
                ui.selectable_value(b, Stone, "Stone")
                    | ui.selectable_value(b, Air, "Air")
                    | ui.selectable_value(b, Water, "Water")
                    | ui.selectable_value(b, Ice, "Ice")
                    | ui.selectable_value(b, Snow, "Snow")
                    | ui.selectable_value(b, Dirt, "Dirt")
                    | ui.selectable_value(b, DesertSand, "DesertSand")
                    | ui.selectable_value(b, BeachSand, "BeachSand")
                    | ui.selectable_value(b, Wood, "Wood")
                    | ui.selectable_value(b, MinedStone, "MinedStone")
                    | ui.selectable_value(b, RedBrick, "RedBrick")
                    | ui.selectable_value(b, Limestone, "Limestone")
                    | ui.selectable_value(b, MinedLimestone, "MinedLimestone")
                    | ui.selectable_value(b, Marble, "Marble")
                    | ui.selectable_value(b, MinedMarble, "MinedMarble")
                    | ui.selectable_value(b, TimeCrystal, "TimeCrystal")
                    | ui.selectable_value(b, SandStone, "SandStone")
                    | ui.selectable_value(b, MinedSandStone, "MinedSandStone")
                    | ui.selectable_value(b, RedMarble, "RedMarble")
                    | ui.selectable_value(b, MinedRedMarble, "MinedRedMarble")
                    | ui.selectable_value(b, Glass, "Glass")
                    | ui.selectable_value(b, SpawnPortalBase, "SpawnPortalBase")
                    | ui.selectable_value(b, GoldBlock, "GoldBlock")
                    | ui.selectable_value(b, GrassDirt, "GrassDirt")
                    | ui.selectable_value(b, SnowDirt, "SnowDirt")
                    | ui.selectable_value(b, LapisLazuli, "LapisLazuli")
                    | ui.selectable_value(b, MinedLapisLazuli, "MinedLapisLazuli")
                    | ui.selectable_value(b, Lava, "Lava")
                    | ui.selectable_value(b, ReinforcedPlatform, "ReinforcedPlatform")
                    | ui.selectable_value(b, SpawnPortalBaseAmethyst, "SpawnPortalBaseAmethyst")
                    | ui.selectable_value(b, SpawnPortalBaseSapphire, "SpawnPortalBaseSapphire")
                    | ui.selectable_value(b, SpawnPortalBaseEmerald, "SpawnPortalBaseEmerald")
                    | ui.selectable_value(b, SpawnPortalBaseRuby, "SpawnPortalBaseRuby")
                    | ui.selectable_value(b, SpawnPortalBaseDiamond, "SpawnPortalBaseDiamond")
                    | ui.selectable_value(b, NorthPole, "NorthPole")
                    | ui.selectable_value(b, SouthPole, "SouthPole")
                    | ui.selectable_value(b, WestPole, "WestPole")
                    | ui.selectable_value(b, EastPole, "EastPole")
                    | ui.selectable_value(b, PortalBase, "PortalBase")
                    | ui.selectable_value(b, PortalBaseAmethyst, "PortalBaseAmethyst")
                    | ui.selectable_value(b, PortalBaseSapphire, "PortalBaseSapphire")
                    | ui.selectable_value(b, PortalBaseEmerald, "PortalBaseEmerald")
                    | ui.selectable_value(b, PortalBaseRuby, "PortalBaseRuby")
                    | ui.selectable_value(b, PortalBaseDiamond, "PortalBaseDiamond")
                    | ui.selectable_value(b, Compost, "Compost")
                    | ui.selectable_value(b, GrassCompost, "GrassCompost")
                    | ui.selectable_value(b, SnowCompost, "SnowCompost")
                    | ui.selectable_value(b, Basalt, "Basalt")
                    | ui.selectable_value(b, MinedBasalt, "MinedBasalt")
                    | ui.selectable_value(b, CopperBlock, "CopperBlock")
                    | ui.selectable_value(b, TinBlock, "TinBlock")
                    | ui.selectable_value(b, BronzeBlock, "BronzeBlock")
                    | ui.selectable_value(b, IronBlock, "IronBlock")
                    | ui.selectable_value(b, SteelBlock, "SteelBlock")
                    | ui.selectable_value(b, BlackSand, "BlackSand")
                    | ui.selectable_value(b, BlackGlass, "BlackGlass")
                    | ui.selectable_value(b, TradePortalBase, "TradePortalBase")
                    | ui.selectable_value(b, TradePortalBaseAmethyst, "TradePortalBaseAmethyst")
                    | ui.selectable_value(b, TradePortalBaseSapphire, "TradePortalBaseSapphire")
                    | ui.selectable_value(b, TradePortalBaseEmerald, "TradePortalBaseEmerald")
                    | ui.selectable_value(b, TradePortalBaseRuby, "TradePortalBaseRuby")
                    | ui.selectable_value(b, TradePortalBaseDiamond, "TradePortalBaseDiamond")
                    | ui.selectable_value(b, PlatinumBlock, "PlatinumBlock")
                    | ui.selectable_value(b, TitaniumBlock, "TitaniumBlock")
                    | ui.selectable_value(b, CarbonFiberBlock, "CarbonFiberBlock")
                    | ui.selectable_value(b, Gravel, "Gravel")
                    | ui.selectable_value(b, AmethystBlock, "AmethystBlock")
                    | ui.selectable_value(b, SapphireBlock, "SapphireBlock")
                    | ui.selectable_value(b, EmeraldBlock, "EmeraldBlock")
                    | ui.selectable_value(b, RubyBlock, "RubyBlock")
                    | ui.selectable_value(b, DiamondBlock, "DiamondBlock")
                    | ui.selectable_value(b, Plaster, "Plaster")
                    | ui.selectable_value(b, LuminousPlaster, "LuminousPlaster")
            }),
    )
}

pub(crate) fn block_content_type_drop_menu(
    ui: &mut egui::Ui,
    b: &mut BlockContentType,
) -> egui::Response {
    use BlockContentType::*;
    wrap_combo_box_resp(
        egui::ComboBox::from_id_salt(ui.id().with("block_content_type_combo_box"))
            .selected_text(format!("{:?}", b))
            .show_ui(ui, |ui| {
                ui.selectable_value(b, Nothing, "Nothing")
                    | ui.selectable_value(b, Flint, "Flint")
                    | ui.selectable_value(b, Clay, "Clay")
                    | ui.selectable_value(b, AppleTreeLeaf, "AppleTreeLeaf")
                    | ui.selectable_value(b, AppleTreeTrunk, "AppleTreeTrunk")
                    | ui.selectable_value(b, AppleTreeTrunkLeaf, "AppleTreeTrunkLeaf")
                    | ui.selectable_value(b, PineTreeLeaf, "PineTreeLeaf")
                    | ui.selectable_value(b, PineTreeTrunk, "PineTreeTrunk")
                    | ui.selectable_value(b, PineTreeTrunkLeaf, "PineTreeTrunkLeaf")
                    | ui.selectable_value(b, MapleTreeLeaf, "MapleTreeLeaf")
                    | ui.selectable_value(b, MapleTreeTrunk, "MapleTreeTrunk")
                    | ui.selectable_value(b, MapleTreeTrunkLeaf, "MapleTreeTrunkLeaf")
                    | ui.selectable_value(b, MangoTreeLeaf, "MangoTreeLeaf")
                    | ui.selectable_value(b, MangoTreeTrunk, "MangoTreeTrunk")
                    | ui.selectable_value(b, MangoTreeTrunkLeaf, "MangoTreeTrunkLeaf")
                    | ui.selectable_value(b, CoconutTreeLeaf, "CoconutTreeLeaf")
                    | ui.selectable_value(b, CoconutTreeTrunk, "CoconutTreeTrunk")
                    | ui.selectable_value(b, OrangeTreeLeaf, "OrangeTreeLeaf")
                    | ui.selectable_value(b, OrangeTreeTrunk, "OrangeTreeTrunk")
                    | ui.selectable_value(b, OrangeTreeTrunkLeaf, "OrangeTreeTrunkLeaf")
                    | ui.selectable_value(b, CherryTreeLeaf, "CherryTreeLeaf")
                    | ui.selectable_value(b, CherryTreeTrunk, "CherryTreeTrunk")
                    | ui.selectable_value(b, CherryTreeTrunkLeaf, "CherryTreeTrunkLeaf")
                    | ui.selectable_value(b, CoffeeTreeLeaf, "CoffeeTreeLeaf")
                    | ui.selectable_value(b, CoffeeTreeTrunk, "CoffeeTreeTrunk")
                    | ui.selectable_value(b, CoffeeTreeTrunkLeaf, "CoffeeTreeTrunkLeaf")
                    | ui.selectable_value(b, DeadPineTreeTrunk, "DeadPineTreeTrunk")
                    | ui.selectable_value(b, DeadPineTreeLeaf, "DeadPineTreeLeaf")
                    | ui.selectable_value(b, DeadOrangeTreeLeaf, "DeadOrangeTreeLeaf")
                    | ui.selectable_value(b, DeadOrangeTreeTrunk, "DeadOrangeTreeTrunk")
                    | ui.selectable_value(b, DeadCherryTreeLeaf, "DeadCherryTreeLeaf")
                    | ui.selectable_value(b, DeadCherryTreeTrunk, "DeadCherryTreeTrunk")
                    | ui.selectable_value(b, Cactus, "Cactus")
                    | ui.selectable_value(b, DeadCactus, "DeadCactus")
                    | ui.selectable_value(b, Workbench, "Workbench")
                    | ui.selectable_value(b, WorkbenchSprite, "WorkbenchSprite")
                    | ui.selectable_value(b, Sprite, "Sprite")
                    | ui.selectable_value(b, CopperOre, "CopperOre")
                    | ui.selectable_value(b, TinOre, "TinOre")
                    | ui.selectable_value(b, IronOre, "IronOre")
                    | ui.selectable_value(b, Oil, "Oil")
                    | ui.selectable_value(b, Coal, "Coal")
                    | ui.selectable_value(b, GoldNuggets, "GoldNuggets")
                    | ui.selectable_value(b, LimeTreeLeaf, "LimeTreeLeaf")
                    | ui.selectable_value(b, LimeTreeTrunk, "LimeTreeTrunk")
                    | ui.selectable_value(b, LimeTreeTrunkLeaf, "LimeTreeTrunkLeaf")
                    | ui.selectable_value(b, DeadLimeTreeLeaf, "DeadLimeTreeLeaf")
                    | ui.selectable_value(b, DeadLimeTreeTrunk, "DeadLimeTreeTrunk")
                    | ui.selectable_value(b, GoldChest, "GoldChest")
                    | ui.selectable_value(b, PlatinumOre, "PlatinumOre")
                    | ui.selectable_value(b, TitaniumOre, "TitaniumOre")
                    | ui.selectable_value(b, AmethystTreeTrunk, "AmethystTreeTrunk")
                    | ui.selectable_value(b, AmethystTreeLeaf, "AmethystTreeLeaf")
                    | ui.selectable_value(b, AmethystTreeTrunkLeaf, "AmethystTreeTrunkLeaf")
                    | ui.selectable_value(b, SapphireTreeTrunk, "SapphireTreeTrunk")
                    | ui.selectable_value(b, SapphireTreeLeaf, "SapphireTreeLeaf")
                    | ui.selectable_value(b, SapphireTreeTrunkLeaf, "SapphireTreeTrunkLeaf")
                    | ui.selectable_value(b, EmeraldTreeTrunk, "EmeraldTreeTrunk")
                    | ui.selectable_value(b, EmeraldTreeLeaf, "EmeraldTreeLeaf")
                    | ui.selectable_value(b, EmeraldTreeTrunkLeaf, "EmeraldTreeTrunkLeaf")
                    | ui.selectable_value(b, RubyTreeTrunk, "RubyTreeTrunk")
                    | ui.selectable_value(b, RubyTreeLeaf, "RubyTreeLeaf")
                    | ui.selectable_value(b, RubyTreeTrunkLeaf, "RubyTreeTrunkLeaf")
                    | ui.selectable_value(b, DiamondTreeTrunk, "DiamondTreeTrunk")
                    | ui.selectable_value(b, DiamondTreeLeaf, "DiamondTreeLeaf")
                    | ui.selectable_value(b, DiamondTreeTrunkLeaf, "DiamondTreeTrunkLeaf")
            }),
    )
}

impl ToGrid for Blockhead {
    fn to_grid(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let actions = format!("{:?}", self.actions);
        actions.as_str().add_row("actions", ui);
        self.clothing_increment_timer
            .add_row("clothingIncrementTimer", ui);
        self.double_time_unlocked.add_row("doubleTimeUnlocked", ui);
        self.interaction_item_index
            .add_row("interactionItemIndex", ui);
        self.interaction_item_sub_index
            .add_row("interactionItemSubIndex", ui);
        self.name.add_row("name", ui);
        self.selected_tool_index.add_row("selectedToolIndex", ui);
        let skin_options = format!("{:?}", self.skin_options);
        skin_options.as_str().add_row("skinOptions", ui);
        let state = format!("{:?}", self.state);
        state.as_str().add_row("state", ui);
        self.final_goal_square_x.add_row("finalGoalSquareX", ui);
        self.final_goal_square_y.add_row("finalGoalSquareY", ui);
        self.load_requires_recalculation
            .add_row("loadRequiresRecalculation", ui);

        ui.label("inventory");
        ui.vertical(|ui| {
            paint_slots(
                ui.id().with("blockhead_inventory_item_grid"),
                self.inventory.deref_mut().as_mut_slice(),
                (Self::INVENTORY_NUM_SLOTS, 1usize),
                ui,
                context,
            );
        });
        ui.end_row();
    }
}

impl InfoUi for Blockhead {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        let obj = self.deref_mut();
        obj.info(ui, context);

        ui.vertical(|ui| {
            ui.heading("Blockhead");
            ui.separator();
            self.add_grid("blockhead_grid", ui, context);
        });
    }
}

impl ToGrid for WorldV2 {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        let blockhead_datas = format!("{:?}", self.blockhead_datas_v2);
        blockhead_datas.as_str().add_row("blockheadDatasv2", ui);

        let circum_nav = format!("{:?}", self.circum_navigate_booleans_data);
        circum_nav
            .as_str()
            .add_row("circumNavigateBooleansData", ui);

        let creation_date = format!("{:?}", self.creation_date);
        creation_date.as_str().add_row("creationDate", ui);

        let distance_food = format!("{:?}", self.distance_ordered_food_types);
        distance_food
            .as_str()
            .add_row("distanceOrderedFoodTypes", ui);

        self.expert_mode.add_row("expertMode", ui);

        let found_items = format!("{:?}", self.found_items);
        found_items.as_str().add_row("foundItems", ui);

        self.host_port.add_row("hostPort", ui);
        self.max_players.add_row("maxPlayers", ui);
        self.migration_complete_v1_7
            .add_row("migrationComplete_1.7", ui);
        self.no_rain_timer.add_row("noRainTimer", ui);
        self.portal_level.add_row("portalLevel", ui);

        let preview = match &self.preview_image_data {
            Some(d) => format!("Some({} bytes)", d.as_ref().len()),
            None => "None".to_owned(),
        };
        preview.as_str().add_row("previewImageData", ui);

        self.random_seed.add_row("randomSeed", ui);
        self.remote_game.add_row("remoteGame", ui);
        self.run_at_launch.add_row("runAtLaunch", ui);

        let save_date = format!("{:?}", self.save_date);
        save_date.as_str().add_row("saveDate", ui);

        self.save_id.add_row("saveID", ui);
        self.save_version.add_row("saveVersion", ui);
        self.start_portal_pos_x.add_row("startPortalPos.x", ui);
        self.start_portal_pos_y.add_row("startPortalPos.y", ui);

        ui.label("translation");
        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut self.translation.0)
                    .speed(FLOAT_SPEED)
                    .prefix("x: "),
            );
            ui.add(
                egui::DragValue::new(&mut self.translation.1)
                    .speed(FLOAT_SPEED)
                    .prefix("y: "),
            );
        });
        ui.end_row();

        self.world_name.add_row("worldName", ui);
        self.world_time.add_row("worldTime", ui);
        self.world_width_macro.add_row("worldWidthMacro", ui);
    }
}

impl InfoUi for WorldV2 {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.vertical(|ui| {
            ui.heading("WorldV2");
            ui.separator();
            self.add_grid("world_v2_grid", ui, context);
        });
    }
}

impl ToGrid for DynamicWorldV2 {
    fn to_grid(&mut self, ui: &mut egui::Ui, _: &mut DwUiContext) {
        self.active_blockhead_index
            .add_row("activeBlockheadIndex", ui);
        self.dynamic_object_id_count
            .add_row("dynamicObjectIDCount", ui);
        self.save_version.add_row("saveVersion", ui);

        let glow = format!("{:?}", self.saved_glow_indices);
        glow.as_str().add_row("savedGlowIndices", ui);

        self.workbench_has_been_crafted
            .add_row("workbenchHasBeenCrafted", ui);
    }
}

impl InfoUi for DynamicWorldV2 {
    fn info(&mut self, ui: &mut egui::Ui, context: &mut DwUiContext) {
        ui.vertical(|ui| {
            ui.heading("DynamicWorldV2");
            ui.separator();
            self.add_grid("dynamic_world_v2_grid", ui, context);
        });
    }
}
