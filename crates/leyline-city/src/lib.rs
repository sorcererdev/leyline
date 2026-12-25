//! The layout of a change between two revisions: which things are drawn, and where each
//! rectangle goes. It takes plain data and holds no git and no store.

pub mod domain;

pub use domain::code::{Code, Line, Mark};
pub use domain::describe::{
    Block, BlockReach, Building, Counts, DescribedReach, Description, District, ReachCause,
    describe,
};
pub use domain::layout::{
    At, CodePaths, Def, Drawn, Folder, Input, Item, Placed, Reach, ReachLanguage, Sources, Thing,
    User, code_bytes, code_paths, layout,
};
pub use domain::page::{live_page, page};
