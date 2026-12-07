// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Synthetic Module Records for host-defined native ES modules with no JS source text.

use core::marker::PhantomData;

use crate::{
    ecmascript::{
        AbstractModule, AbstractModuleMethods, AbstractModuleRecord, AbstractModuleSlots, Agent,
        HostDefined, JsResult, Module, ModuleEnvironment, Promise, PromiseCapability, Realm,
        ResolveSetEntry, ResolvedBinding, SourceTextModule, String, Value, new_module_environment,
    },
    engine::{Bindable, GcScope, HeapRootData, NoGcScope, bindable_handle},
    heap::{
        CompactionLists, CreateHeapData, Heap, HeapIndexHandle, HeapMarkAndSweep, WorkQueues,
    },
};

#[derive(Debug)]
pub(crate) struct SyntheticModuleRecord<'a> {
    abstract_fields: AbstractModuleRecord<'a>,
    export_names: Box<[String<'a>]>,
    export_values: Box<[Value<'a>]>,
}

bindable_handle!(SyntheticModuleRecord);

unsafe impl Send for SyntheticModuleRecord<'_> {}

#[derive(Debug, Default)]
pub(crate) struct SyntheticModuleHeap(pub(crate) Vec<SyntheticModuleRecord<'static>>);

impl core::ops::Deref for SyntheticModuleHeap {
    type Target = Vec<SyntheticModuleRecord<'static>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for SyntheticModuleHeap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// A native host-constructed ES Module Record with pre-populated bindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct SyntheticModule<'a>(u32, PhantomData<SyntheticModuleRecord<'a>>);

bindable_handle!(SyntheticModule);

impl HeapIndexHandle for SyntheticModule<'_> {
    const _DEF: Self = Self(u32::MAX, PhantomData);

    #[inline]
    fn from_index_u32(index: u32) -> Self {
        Self(index, PhantomData)
    }

    #[inline]
    fn get_index_u32(self) -> u32 {
        self.0
    }
}

#[doc(hidden)]
impl AsRef<[SyntheticModuleRecord<'static>]> for Agent {
    fn as_ref(&self) -> &[SyntheticModuleRecord<'static>] {
        &self.heap.synthetic_module_records
    }
}

#[doc(hidden)]
impl AsMut<[SyntheticModuleRecord<'static>]> for Agent {
    fn as_mut(&mut self) -> &mut [SyntheticModuleRecord<'static>] {
        &mut self.heap.synthetic_module_records
    }
}

impl<'a> SyntheticModule<'a> {
    pub(crate) fn get<'agent>(self, agent: &'agent Agent) -> &'agent SyntheticModuleRecord<'a> {
        // SAFETY: SyntheticModuleRecord is covariant over its lifetime.
        unsafe {
            core::mem::transmute::<&SyntheticModuleRecord<'static>, &SyntheticModuleRecord<'a>>(
                &agent.heap.synthetic_module_records[self.get_index()],
            )
        }
    }

    pub(crate) fn get_mut<'agent>(
        self,
        agent: &'agent mut Agent,
    ) -> &'agent mut SyntheticModuleRecord<'a> {
        // SAFETY: SyntheticModuleRecord is covariant over its lifetime.
        unsafe {
            core::mem::transmute::<
                &mut SyntheticModuleRecord<'static>,
                &mut SyntheticModuleRecord<'a>,
            >(&mut agent.heap.synthetic_module_records[self.get_index()])
        }
    }
}

/// Create a synthetic ES module whose exports are directly bound to native Nova values.
pub fn create_synthetic_module<'a>(
    agent: &mut Agent,
    realm: Realm,
    exports: &[(String, Value)],
    host_defined: Option<HostDefined>,
    gc: NoGcScope<'a, '_>,
) -> SyntheticModule<'a> {
    let export_names = exports
        .iter()
        .map(|(name, _)| name.unbind())
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let export_values = exports
        .iter()
        .map(|(_, value)| value.unbind())
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let record = SyntheticModuleRecord {
        abstract_fields: AbstractModuleRecord::new(realm.unbind(), host_defined),
        export_names,
        export_values,
    };
    agent.heap.create(record).bind(gc)
}

impl AbstractModuleSlots for SyntheticModule<'_> {
    fn environment<'a>(
        self,
        agent: &Agent,
        gc: NoGcScope<'a, '_>,
    ) -> Option<ModuleEnvironment<'a>> {
        self.get(agent).abstract_fields.environment().bind(gc)
    }

    fn set_environment(self, agent: &mut Agent, env: ModuleEnvironment) {
        self.get_mut(agent).abstract_fields.set_environment(env);
    }

    fn namespace<'a>(self, agent: &Agent, gc: NoGcScope<'a, '_>) -> Option<Module<'a>> {
        self.get(agent).abstract_fields.namespace().bind(gc)
    }

    fn set_namespace(self, agent: &mut Agent, namespace: Module) {
        self.get_mut(agent).abstract_fields.set_namespace(namespace);
    }

    fn realm<'a>(self, agent: &Agent, gc: NoGcScope<'a, '_>) -> Realm<'a> {
        self.get(agent).abstract_fields.realm().bind(gc)
    }

    fn host_defined(self, agent: &Agent) -> Option<HostDefined> {
        self.get(agent).abstract_fields.host_defined()
    }
}

impl AbstractModuleMethods for SyntheticModule<'_> {
    fn load_requested_modules<'a>(
        self,
        agent: &mut Agent,
        _host_defined: Option<HostDefined>,
        gc: NoGcScope<'a, '_>,
    ) -> Promise<'a> {
        let capability = PromiseCapability::new(agent, gc);
        capability.internal_fulfill(agent, Value::Undefined, gc);
        capability.promise.bind(gc)
    }

    fn get_exported_names<'a>(
        self,
        agent: &Agent,
        _export_start_set: &mut Vec<SourceTextModule<'a>>,
        gc: NoGcScope<'a, '_>,
    ) -> Vec<String<'a>> {
        self.get(agent)
            .export_names
            .iter()
            .map(|name| name.bind(gc))
            .collect()
    }

    fn resolve_export<'a>(
        self,
        agent: &Agent,
        export_name: String,
        _resolve_set: &mut Vec<ResolveSetEntry<'a>>,
        gc: NoGcScope<'a, '_>,
    ) -> Option<ResolvedBinding<'a>> {
        let export_name = export_name.bind(gc);
        if self
            .get(agent)
            .export_names
            .iter()
            .any(|name| *name == export_name)
        {
            Some(ResolvedBinding::Resolved {
                module: AbstractModule::from(self).bind(gc),
                binding_name: Some(export_name),
            })
        } else {
            None
        }
    }

    fn link<'a>(self, agent: &mut Agent, gc: NoGcScope<'a, '_>) -> JsResult<'a, ()> {
        if self.environment(agent, gc).is_some() {
            return Ok(());
        }
        let env = new_module_environment(agent, None, gc);
        let pairs: Vec<(String<'static>, Value<'static>)> = {
            let record = self.get(agent);
            record
                .export_names
                .iter()
                .zip(record.export_values.iter())
                .map(|(name, value)| (name.unbind(), value.unbind()))
                .collect()
        };
        for (name, value) in pairs {
            env.create_immutable_binding(agent, name);
            env.initialize_binding(agent, name, value);
        }
        self.set_environment(agent, env);
        Ok(())
    }

    fn evaluate<'gc>(self, agent: &mut Agent, gc: GcScope<'gc, '_>) -> Promise<'gc> {
        let nogc = gc.into_nogc();
        let capability = PromiseCapability::new(agent, nogc);
        capability.internal_fulfill(agent, Value::Undefined, nogc);
        capability.promise.bind(nogc)
    }
}

impl From<SyntheticModule<'_>> for HeapRootData {
    fn from(value: SyntheticModule<'_>) -> Self {
        HeapRootData::SyntheticModule(value.unbind())
    }
}

impl TryFrom<HeapRootData> for SyntheticModule<'_> {
    type Error = ();

    fn try_from(value: HeapRootData) -> Result<Self, Self::Error> {
        match value {
            HeapRootData::SyntheticModule(v) => Ok(v),
            _ => Err(()),
        }
    }
}

impl<'a> CreateHeapData<SyntheticModuleRecord<'a>, SyntheticModule<'a>> for Heap {
    fn create(&mut self, data: SyntheticModuleRecord<'a>) -> SyntheticModule<'a> {
        let index = u32::try_from(self.synthetic_module_records.len())
            .expect("SyntheticModuleRecord count overflowed");
        self.synthetic_module_records.push(data.unbind());
        self.alloc_counter += core::mem::size_of::<SyntheticModuleRecord<'static>>();
        SyntheticModule(index, PhantomData)
    }
}

impl HeapMarkAndSweep for SyntheticModule<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.synthetic_module_records.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions
            .synthetic_module_records
            .shift_u32_index(&mut self.0);
    }
}

impl HeapMarkAndSweep for SyntheticModuleRecord<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            abstract_fields,
            export_names,
            export_values,
        } = self;
        abstract_fields.mark_values(queues);
        export_names.as_ref().mark_values(queues);
        export_values.as_ref().mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            abstract_fields,
            export_names,
            export_values,
        } = self;
        abstract_fields.sweep_values(compactions);
        export_names.as_mut().sweep_values(compactions);
        export_values.as_mut().sweep_values(compactions);
    }
}
