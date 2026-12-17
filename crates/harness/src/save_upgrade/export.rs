//! Built only in a temporary copy of the current checkout. The patch changes serialization alone.
use super::SaveFile;
use crate::GameplayService;

impl GameplayService {
    pub fn export_legacy_save() -> Result<(), Box<dyn std::error::Error>> {
        let mut args = std::env::args_os().skip(1);
        let source = args.next().ok_or("missing source")?;
        let output = args.next().ok_or("missing output")?;
        let bytes = std::fs::read(source)?;
        let (save, rest) = postcard::take_from_bytes::<SaveFile>(&bytes)?;
        if !rest.is_empty() || (save.version, save.world.version) != (62, 77) {
            return Err("expected save 62 / snapshot 77".into());
        }
        std::fs::write(output, postcard::to_allocvec(&save)?)?;
        Ok(())
    }
}
