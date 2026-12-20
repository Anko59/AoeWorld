//! The WASM backend: one wasmtime store and instance per bot, with a memory
//! cap and a fuel cap, and an empty linker (the guest can import nothing).
use wasmtime::{
    Config, Engine, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder,
    TypedFunc,
};

/// Per-bot linear memory cap, bytes.
pub const MEMORY_CAP: usize = 16 << 20;
/// Per-decision instruction budget (wasmtime fuel, about one unit per instruction).
pub const FUEL_CAP: u64 = 50_000_000;

fn text(error: wasmtime::Error) -> String {
    format!("{error:#}")
}

pub struct Runtime {
    engine: Engine,
    module: Module,
}

impl Runtime {
    pub fn compile(wasm: &[u8]) -> Result<Self, String> {
        let mut config = Config::new();
        config.consume_fuel(true);
        let engine = Engine::new(&config).map_err(text)?;
        let module = Module::new(&engine, wasm).map_err(text)?;
        Ok(Self { engine, module })
    }

    /// Names of everything the guest asks the host for. Must stay empty.
    pub fn imports(&self) -> Vec<String> {
        self.module
            .imports()
            .map(|i| format!("{}.{}", i.module(), i.name()))
            .collect()
    }

    pub fn bot(&self) -> Result<Bot, String> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(MEMORY_CAP)
            .instances(1)
            .memories(1)
            .tables(1)
            .build();
        let mut store = Store::new(&self.engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(FUEL_CAP).map_err(text)?;
        let instance = Linker::new(&self.engine)
            .instantiate(&mut store, &self.module)
            .map_err(text)?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or("no memory export")?;
        let input = instance.get_typed_func(&mut store, "input").map_err(text)?;
        let decide = instance
            .get_typed_func(&mut store, "decide")
            .map_err(text)?;
        let output_len = instance
            .get_typed_func(&mut store, "output_len")
            .map_err(text)?;
        Ok(Bot {
            store,
            instance,
            memory,
            input,
            decide,
            output_len,
            fuel_used: 0,
        })
    }
}

pub struct Bot {
    store: Store<StoreLimits>,
    instance: Instance,
    memory: Memory,
    input: TypedFunc<u32, u32>,
    decide: TypedFunc<(), u32>,
    output_len: TypedFunc<(), u32>,
    /// Fuel the last decision burned.
    pub fuel_used: u64,
}

impl Bot {
    pub fn decide(&mut self, observation: &[u8]) -> Result<Vec<u8>, String> {
        self.store.set_fuel(FUEL_CAP).map_err(text)?;
        let ptr = self
            .input
            .call(&mut self.store, observation.len() as u32)
            .map_err(text)?;
        self.memory
            .write(&mut self.store, ptr as usize, observation)
            .map_err(|e| e.to_string())?;
        let out = self.decide.call(&mut self.store, ()).map_err(text)?;
        let out_len = self.output_len.call(&mut self.store, ()).map_err(text)?;
        let mut orders = vec![0u8; out_len as usize];
        self.memory
            .read(&self.store, out as usize, &mut orders)
            .map_err(|e| e.to_string())?;
        self.fuel_used = FUEL_CAP - self.store.get_fuel().map_err(text)?;
        Ok(orders)
    }

    /// Bytes of linear memory the bot holds right now.
    pub fn memory_bytes(&self) -> usize {
        self.memory.data_size(&self.store)
    }

    /// Call an export that takes nothing or one number and may never return.
    pub fn call_misbehaving(&mut self, export: &str, argument: u32) -> Result<u32, String> {
        self.store.set_fuel(FUEL_CAP).map_err(text)?;
        let func = self
            .instance
            .get_typed_func::<u32, u32>(&mut self.store, export)
            .map_err(text)?;
        func.call(&mut self.store, argument).map_err(text)
    }
}
