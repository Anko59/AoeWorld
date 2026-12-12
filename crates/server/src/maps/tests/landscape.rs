use super::*;

#[tokio::test]
async fn composed_chunks_use_the_current_format_and_authoritative_resources() {
    let request = MapRequest {
        requested_side_meters: 328,
        compression: aoe_map::Ratio::new(2, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    assert_eq!(
        crate::gameplay_map::map_metadata(&package).terrain_schema_version,
        aoe_map::MAP_SCHEMA_VERSION
    );
    let config = crate::Config {
        bind: "127.0.0.1:0".parse().expect("bind"),
        scenario: aoe_scenario::SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: None,
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    let state = crate::AppState::new(&config, "landscape-chunk-contract").expect("state");
    state
        .map_packages
        .write()
        .await
        .insert(package.content_hash_hex(), package.clone());
    let hash = package.content_hash_hex();
    let generated = chunk(
        Path((hash.clone(), 2, 2)),
        State(state.clone()),
        HeaderMap::new(),
    )
    .await
    .expect("chunk")
    .0;
    assert!(generated.payload_hex.starts_with("05"));
    let scene = generated.decode().expect("composed decode");
    assert_eq!(scene.tiles.len(), 18 * 18);
    let generator = package.generator();
    assert_eq!(
        scene,
        generator
            .landscape_chunk_with_cancel(2, 2, &|| false)
            .expect("generated scene")
    );
    for resource in &scene.resources {
        assert_eq!(
            generator
                .object_at_with_cancel(resource.node.tile, &|| false)
                .expect("object"),
            Some(resource.node)
        );
    }
    let cached = chunk(Path((hash, 2, 2)), State(state.clone()), HeaderMap::new())
        .await
        .expect("cached")
        .0;
    assert_eq!(cached, generated);
    assert_eq!(
        chunk(
            Path((package.content_hash_hex(), 3, 0)),
            State(state),
            HeaderMap::new()
        )
        .await
        .err(),
        Some(StatusCode::NOT_FOUND)
    );
}

#[test]
fn landscape_jobs_share_page_reads_within_one_chunk_only() {
    use std::sync::atomic::AtomicUsize;

    #[derive(Debug)]
    struct Source(MemoryPageProvider, AtomicUsize);

    impl EnvironmentPageProvider for Source {
        fn page(
            &self,
            key: EnvironmentPageKey,
            cancelled: &dyn Fn() -> bool,
        ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
            self.1.fetch_add(1, Ordering::Relaxed);
            self.0.page(key, cancelled)
        }
    }

    let (package, pages) = stored::modeled(MAP_GENERATOR_VERSION);
    let count = pages.len();
    let source = Arc::new(Source(
        MemoryPageProvider {
            pages: pages.into_iter().map(|p| (p.key(), Arc::new(p))).collect(),
        },
        AtomicUsize::new(0),
    ));
    let reference = package
        .generator_with_page_provider(source.clone())
        .expect("reference terrain")
        .landscape_chunk_with_cancel(0, 0, &|| false)
        .expect("reference landscape");
    let direct = source.1.swap(0, Ordering::Relaxed);
    for _ in 0..2 {
        let job = chunks::landscape_worker(&package, source.clone()).expect("terrain worker");
        let scene = job
            .landscape_chunk_with_cancel(0, 0, &|| false)
            .expect("landscape");
        assert_eq!(scene, reference);
        let calls = source.1.swap(0, Ordering::Relaxed);
        assert!((1..=count).contains(&calls));
        assert!(calls < direct);
        assert_eq!(
            job.landscape_chunk_with_cancel(0, 0, &|| true),
            Err(EnvironmentPageError::Cancelled)
        );
    }
}
