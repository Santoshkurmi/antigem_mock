//! No WASI. Only map(i32) -> i32. Validation never invokes module code.
use super::*;
const ABI: Diagnostic = Diagnostic("extension_abi");
const CAP: Diagnostic = Diagnostic("extension_capability");
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Module {
    abi: String,
    capabilities: Vec<String>,
    base64: String,
}
impl Module {
    pub fn inspect(self) -> Result<Vec<u8>> {
        if self.abi != "map-i32/v1" {
            return Err(ABI);
        }
        if self.capabilities != ["map_i32"] {
            return Err(CAP);
        }
        let raw = STANDARD.decode(self.base64).map_err(|_| ABI)?;
        if raw.len() > 16384 {
            return Err(LIMIT);
        }
        #[cfg(feature = "extensions")]
        {
            instantiate(&raw)?;
            Ok(raw)
        }
        #[cfg(not(feature = "extensions"))]
        {
            Err(MODULE)
        }
    }
}

#[cfg(feature = "extensions")]
fn instantiate(
    raw: &[u8],
) -> Result<(wasmi::Store<wasmi::StoreLimits>, wasmi::TypedFunc<i32, i32>)> {
    use wasmi::{Config, Engine, Linker, Store, StoreLimitsBuilder};
    let mut config = Config::default();
    config
        .consume_fuel(true)
        .allow_start_fn(false)
        .floats(false)
        .wasm_multi_memory(false)
        .set_max_recursion_depth(32)
        .ignore_custom_sections(true);
    let engine = Engine::new(&config);
    let m = wasmi::Module::new(&engine, raw).map_err(|_| ABI)?;
    if m.imports().next().is_some() {
        return Err(CAP);
    }
    let mut store = Store::new(
        &engine,
        StoreLimitsBuilder::new()
            .memory_size(65536)
            .memories(1)
            .tables(0)
            .instances(1)
            .trap_on_grow_failure(true)
            .build(),
    );
    store.limiter(|s| s);
    store.set_fuel(10000).map_err(|_| ABI)?;
    let instance = Linker::new(&engine)
        .instantiate_and_start(&mut store, &m)
        .map_err(|_| Diagnostic("extension_memory"))?;
    let function = instance
        .get_typed_func::<i32, i32>(&store, "map")
        .map_err(|_| ABI)?;
    Ok((store, function))
}
#[cfg(feature = "extensions")]
pub(super) async fn run(raw: Arc<Vec<u8>>, input: i32) -> Result<i32> {
    use std::time::Duration;
    static PERMITS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let permit = PERMITS
        .try_acquire()
        .map_err(|_| Diagnostic("extension_busy"))?;
    tokio::time::timeout(
        Duration::from_millis(250),
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let (mut store, func) = instantiate(&raw)?;
            func.call(&mut store, input)
                .map_err(|_| Diagnostic("extension_trap"))
        }),
    )
    .await
    .map_err(|_| Diagnostic("extension_timeout"))?
    .map_err(|_| Diagnostic("extension_worker"))?
}
#[cfg(not(feature = "extensions"))]
pub(super) async fn run(_: Arc<Vec<u8>>, _: i32) -> Result<i32> {
    Err(MODULE)
}
