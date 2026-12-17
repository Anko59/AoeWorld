fn main() -> Result<(), Box<dyn std::error::Error>> {
    aoe_server::GameplayService::export_legacy_save()
}
