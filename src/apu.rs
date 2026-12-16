//! The xapu command layout (packed, as the title writes it).

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct CommandId {
    pub kind: u32,
    pub stream: u32,
    pub sequence: u32,
    pub options: u32,
    pub context: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct Process {
    pub id: CommandId,
    pub pitch_ramp: f32,
    pub target_pitch: f32,
    pub first_frame: u32,
    pub frame_count: u32,
    pub input_length: u32,
    pub input: *const u8,
    pub output_length: u32,
    pub output: *mut u8,
}

pub const ACTIVATE: u32 = 1;
pub const DEACTIVATE: u32 = 2;
pub const PROCESS: u32 = 3;
pub const RESET: u32 = 5;

const _: () = assert!(std::mem::offset_of!(Process, input_length) == 0x28);
const _: () = assert!(std::mem::offset_of!(Process, input) == 0x2C);
