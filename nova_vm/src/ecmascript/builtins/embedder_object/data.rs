// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use core::any::Any;
use core::fmt;

use crate::{
    ecmascript::types::{Object, OrdinaryObject, Value},
    heap::{CompactionLists, HeapMarkAndSweep, WorkQueues},
};

pub(crate) struct EmbedderObjectHeapData<'a> {
    pub(crate) backing_object: Option<OrdinaryObject<'a>>,
    pub(crate) prototype: Option<Object<'a>>,
    pub(crate) data: Option<Box<dyn Any + Send>>,
    pub(crate) internal_values: Vec<Value<'a>>,
    pub(crate) methods: Option<&'static super::EmbedderObjectMethods>,
}

impl fmt::Debug for EmbedderObjectHeapData<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EmbedderObjectHeapData")
            .field("backing_object", &self.backing_object)
            .field("prototype", &self.prototype)
            .field("has_data", &self.data.is_some())
            .finish()
    }
}

impl HeapMarkAndSweep for EmbedderObjectHeapData<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        let Self {
            backing_object,
            prototype,
            data: _,
            internal_values,
            methods: _,
        } = self;
        backing_object.mark_values(queues);
        prototype.mark_values(queues);
        internal_values.mark_values(queues);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        let Self {
            backing_object,
            prototype,
            data: _,
            internal_values,
            methods: _,
        } = self;
        backing_object.sweep_values(compactions);
        prototype.sweep_values(compactions);
        internal_values.sweep_values(compactions);
    }
}
