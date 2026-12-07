// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

mod data;

pub(crate) use data::*;

use core::any::Any;

use crate::{
    ecmascript::{
        InternalMethods, InternalSlots, JsResult, Object, ObjectShape, OrdinaryObject,
        PropertyDescriptor, PropertyKey, PropertyLookupCache, SetResult, TryError, TryGetResult,
        TryHasResult, TryResult, Value, execution::Agent, js_result_into_try, object_handle,
        ordinary_define_own_property, ordinary_delete, ordinary_get, ordinary_get_own_property,
        ordinary_has_property, ordinary_own_property_keys, ordinary_prevent_extensions,
        ordinary_set, ordinary_try_get, ordinary_try_has_property, ordinary_try_set, unwrap_try,
    },
    engine::{Bindable, GcScope, NoGcScope, Scopable},
    heap::{
        ArenaAccess, ArenaAccessMut, BaseIndex, CompactionLists, HeapIndexHandle, HeapMarkAndSweep,
        HeapSweepWeakReference, WorkQueues, arena_vec_access,
    },
};

/// Hook signature for `[[GetOwnProperty]]` on exotic embedder objects.
pub type EmbedderGetOwnPropertyFn =
    for<'gc, 'scope> fn(
        &mut Agent,
        EmbedderObject<'static>,
        property_key: PropertyKey<'static>,
        GcScope<'gc, 'scope>,
    ) -> JsResult<'gc, Option<PropertyDescriptor<'gc>>>;

/// Hook signature for `[[DefineOwnProperty]]` on exotic embedder objects.
pub type EmbedderDefineOwnPropertyFn = for<'gc, 'scope> fn(
    &mut Agent,
    EmbedderObject<'static>,
    property_key: PropertyKey<'static>,
    property_descriptor: PropertyDescriptor<'static>,
    GcScope<'gc, 'scope>,
) -> JsResult<'gc, bool>;

/// Hook signature for `[[HasProperty]]` on exotic embedder objects.
pub type EmbedderHasPropertyFn = for<'gc, 'scope> fn(
    &mut Agent,
    EmbedderObject<'static>,
    property_key: PropertyKey<'static>,
    GcScope<'gc, 'scope>,
) -> JsResult<'gc, bool>;

/// Hook signature for `[[Get]]` on exotic embedder objects.
pub type EmbedderGetFn = for<'gc, 'scope> fn(
    &mut Agent,
    EmbedderObject<'static>,
    property_key: PropertyKey<'static>,
    receiver: Value<'static>,
    GcScope<'gc, 'scope>,
) -> JsResult<'gc, Value<'gc>>;

/// Hook signature for `[[Set]]` on exotic embedder objects.
pub type EmbedderSetFn = for<'gc, 'scope> fn(
    &mut Agent,
    EmbedderObject<'static>,
    property_key: PropertyKey<'static>,
    value: Value<'static>,
    receiver: Value<'static>,
    GcScope<'gc, 'scope>,
) -> JsResult<'gc, bool>;

/// Hook signature for `[[Delete]]` on exotic embedder objects.
pub type EmbedderDeleteFn = for<'gc, 'scope> fn(
    &mut Agent,
    EmbedderObject<'static>,
    property_key: PropertyKey<'static>,
    GcScope<'gc, 'scope>,
) -> JsResult<'gc, bool>;

/// Hook signature for `[[OwnPropertyKeys]]` on exotic embedder objects.
pub type EmbedderOwnPropertyKeysFn = for<'gc, 'scope> fn(
    &mut Agent,
    EmbedderObject<'static>,
    GcScope<'gc, 'scope>,
) -> JsResult<'gc, Vec<PropertyKey<'gc>>>;

/// Hook signature for `[[PreventExtensions]]` on exotic embedder objects.
pub type EmbedderPreventExtensionsFn = for<'gc, 'scope> fn(
    &mut Agent,
    EmbedderObject<'static>,
    GcScope<'gc, 'scope>,
) -> JsResult<'gc, bool>;

/// Optional native hooks for exotic embedder objects.
///
/// Hooks receive unbound handles and must root them before any collecting operation.
/// Omitted hooks retain the ordinary object behavior.
#[derive(Default, Debug)]
pub struct EmbedderObjectMethods {
    /// Read an own property including virtual properties.
    pub get_own_property: Option<EmbedderGetOwnPropertyFn>,
    /// Define an own property or invoke an exotic setter.
    pub define_own_property: Option<EmbedderDefineOwnPropertyFn>,
    /// Check property presence across the prototype chain.
    pub has_property: Option<EmbedderHasPropertyFn>,
    /// Read a property with its original receiver.
    pub get: Option<EmbedderGetFn>,
    /// Write a property with its original receiver.
    pub set: Option<EmbedderSetFn>,
    /// Delete an own property.
    pub delete: Option<EmbedderDeleteFn>,
    /// Enumerate virtual and ordinary own keys.
    pub own_property_keys: Option<EmbedderOwnPropertyKeysFn>,
    /// Control whether the object can become non-extensible.
    pub prevent_extensions: Option<EmbedderPreventExtensionsFn>,
}

/// Embedder objects let host runtimes attach typed native Rust data directly
/// to a JavaScript object with a custom prototype and automatic GC drop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct EmbedderObject<'a>(BaseIndex<'a, EmbedderObjectHeapData<'static>>);
object_handle!(EmbedderObject);
arena_vec_access!(EmbedderObject, 'a, EmbedderObjectHeapData, embedder_objects);

impl<'a> EmbedderObject<'a> {
    /// Allocate a new embedder object holding native Rust data and an optional prototype.
    pub fn new<T: Any + Send + 'static>(
        agent: &mut Agent,
        data: T,
        prototype: Option<Object>,
        gc: NoGcScope<'a, '_>,
    ) -> Self {
        let index =
            u32::try_from(agent.heap.embedder_objects.len()).expect("EmbedderObject heap overflow");
        agent.heap.embedder_objects.push(EmbedderObjectHeapData {
            backing_object: None,
            prototype: prototype.unbind(),
            data: Some(Box::new(data)),
            internal_values: Vec::new(),
            methods: None,
        });
        Self::from_index_u32(index).bind(gc)
    }

    /// Install native exotic behavior on this object.
    pub fn set_internal_methods(self, agent: &mut Agent, methods: &'static EmbedderObjectMethods) {
        self.get_mut(agent).methods = Some(methods);
    }

    /// Borrow the embedded native data if it matches type `T`.
    pub fn data<T: Any + Send + 'static>(self, agent: &Agent) -> Option<&T> {
        self.unbind()
            .get(agent)
            .data
            .as_deref()
            .and_then(|value| value.downcast_ref::<T>())
    }

    /// Mutably borrow the embedded native data if it matches type `T`.
    pub fn data_mut<T: Any + Send + 'static>(self, agent: &mut Agent) -> Option<&mut T> {
        self.unbind()
            .get_mut(agent)
            .data
            .as_deref_mut()
            .and_then(|value| value.downcast_mut::<T>())
    }

    /// Take ownership of the embedded native data, leaving the slot empty.
    pub fn take_data<T: Any + Send + 'static>(self, agent: &mut Agent) -> Option<T> {
        let slot = &mut self.get_mut(agent).data;
        if slot.as_deref().is_some_and(|value| value.is::<T>()) {
            slot.take()
                .and_then(|boxed| boxed.downcast::<T>().ok())
                .map(|boxed| *boxed)
        } else {
            None
        }
    }

    /// Check whether this embedder object currently holds native data of type `T`.
    pub fn has_data<T: Any + Send + 'static>(self, agent: &Agent) -> bool {
        self.get(agent)
            .data
            .as_deref()
            .is_some_and(|value| value.is::<T>())
    }

    /// Read a JavaScript reference retained and traced by this object.
    pub fn get_internal_value(self, agent: &Agent, index: usize) -> Value<'static> {
        self.get(agent)
            .internal_values
            .get(index)
            .copied()
            .unwrap_or(Value::Undefined)
            .unbind()
    }

    /// Retain a JavaScript reference without exposing an own property.
    pub fn set_internal_value(self, agent: &mut Agent, index: usize, value: Value) {
        let values = &mut self.get_mut(agent).internal_values;
        if values.len() <= index {
            values.resize(index + 1, Value::Undefined);
        }
        values[index] = value.unbind();
    }
}

impl<'a> InternalSlots<'a> for EmbedderObject<'a> {
    #[inline(always)]
    fn get_backing_object(self, agent: &Agent) -> Option<OrdinaryObject<'static>> {
        self.get(agent).backing_object.unbind()
    }

    fn set_backing_object(self, agent: &mut Agent, backing_object: OrdinaryObject<'static>) {
        assert!(
            self.get_mut(agent)
                .backing_object
                .replace(backing_object.unbind())
                .is_none()
        );
    }

    fn create_backing_object(self, agent: &mut Agent) -> OrdinaryObject<'static> {
        let prototype = self.internal_prototype(agent);
        let backing_object = OrdinaryObject::create_object(agent, prototype, &[])
            .expect("Should perform GC here")
            .unbind();
        self.set_backing_object(agent, backing_object);
        backing_object
    }

    fn object_shape(self, agent: &mut Agent) -> ObjectShape<'static> {
        if let Some(bo) = self.get_backing_object(agent) {
            bo.object_shape(agent)
        } else {
            let prototype = self.internal_prototype(agent);
            ObjectShape::get_shape_for_prototype(agent, prototype)
        }
    }

    fn internal_extensible(self, agent: &Agent) -> bool {
        if let Some(backing_object) = self.get_backing_object(agent) {
            backing_object.internal_extensible(agent)
        } else {
            true
        }
    }

    fn internal_set_extensible(self, agent: &mut Agent, value: bool) {
        if let Some(backing_object) = self.get_backing_object(agent) {
            backing_object.internal_set_extensible(agent, value);
        } else if !value {
            let backing_object = self.create_backing_object(agent);
            backing_object.internal_set_extensible(agent, false);
        }
    }

    fn internal_prototype(self, agent: &Agent) -> Option<Object<'static>> {
        if let Some(backing_object) = self.get_backing_object(agent) {
            backing_object.internal_prototype(agent)
        } else {
            self.get(agent).prototype.unbind().or_else(|| {
                Some(
                    agent
                        .current_realm_record()
                        .intrinsics()
                        .object_prototype()
                        .into(),
                )
            })
        }
    }

    fn internal_set_prototype(self, agent: &mut Agent, prototype: Option<Object>) {
        if let Some(backing_object) = self.get_backing_object(agent) {
            backing_object.internal_set_prototype(agent, prototype);
        } else if prototype.is_none() {
            let backing_object = self.create_backing_object(agent);
            backing_object.internal_set_prototype(agent, None);
        } else {
            self.get_mut(agent).prototype = prototype.unbind();
        }
    }
}

impl<'a> InternalMethods<'a> for EmbedderObject<'a> {
    fn try_get_own_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, Option<PropertyDescriptor<'gc>>> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.get_own_property)
        {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        TryResult::Continue(match self.get_backing_object(agent) {
            Some(backing_object) => {
                let o: Object = self.into();
                ordinary_get_own_property(
                    agent,
                    o.bind(gc),
                    backing_object,
                    property_key,
                    cache,
                    gc,
                )
            }
            None => None,
        })
    }
    fn internal_get_own_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Option<PropertyDescriptor<'gc>>> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.get_own_property)
        {
            return callback(agent, self.unbind(), property_key.unbind(), gc);
        }

        Ok(unwrap_try(self.try_get_own_property(
            agent,
            property_key,
            None,
            gc.into_nogc(),
        )))
    }
    fn try_define_own_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        property_descriptor: PropertyDescriptor,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, bool> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.define_own_property)
        {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        let backing_object = self
            .get_backing_object(agent)
            .unwrap_or_else(|| self.create_backing_object(agent));
        js_result_into_try(ordinary_define_own_property(
            agent,
            self.into(),
            backing_object,
            property_key,
            property_descriptor,
            cache,
            gc,
        ))
    }
    fn internal_define_own_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        property_descriptor: PropertyDescriptor,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, bool> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.define_own_property)
        {
            return callback(
                agent,
                self.unbind(),
                property_key.unbind(),
                property_descriptor.unbind(),
                gc,
            );
        }

        Ok(unwrap_try(self.try_define_own_property(
            agent,
            property_key,
            property_descriptor,
            None,
            gc.into_nogc(),
        )))
    }
    fn try_has_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, TryHasResult<'gc>> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.has_property)
        {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        ordinary_try_has_property(
            agent,
            self.into(),
            self.get_backing_object(agent),
            property_key,
            cache,
            gc,
        )
    }
    fn internal_has_property<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, bool> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.has_property)
        {
            return callback(agent, self.unbind(), property_key.unbind(), gc);
        }

        let property_key = property_key.bind(gc.nogc());
        match self.get_backing_object(agent) {
            Some(backing_object) => ordinary_has_property(
                agent,
                self.into(),
                backing_object,
                property_key.unbind(),
                gc,
            ),
            None => {
                let property_key = property_key.scope(agent, gc.nogc());
                let parent = self
                    .internal_get_prototype_of(agent, gc.reborrow())
                    .unbind()?
                    .bind(gc.nogc());

                if let Some(parent) = parent {
                    parent
                        .unbind()
                        .internal_has_property(agent, property_key.get(agent), gc)
                } else {
                    Ok(false)
                }
            }
        }
    }
    fn try_get<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        receiver: Value,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, TryGetResult<'gc>> {
        if let Some(callback) = self.get(agent).methods.and_then(|methods| methods.get) {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        ordinary_try_get(
            agent,
            self.into(),
            self.get_backing_object(agent),
            property_key,
            receiver,
            cache,
            gc,
        )
    }
    fn internal_get<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        receiver: Value,
        mut gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Value<'gc>> {
        if let Some(callback) = self.get(agent).methods.and_then(|methods| methods.get) {
            return callback(
                agent,
                self.unbind(),
                property_key.unbind(),
                receiver.unbind(),
                gc,
            );
        }

        let property_key = property_key.bind(gc.nogc());
        match self.get_backing_object(agent) {
            Some(backing_object) => {
                ordinary_get(agent, backing_object, property_key.unbind(), receiver, gc)
            }
            None => {
                let property_key = property_key.scope(agent, gc.nogc());
                let Some(parent) = self
                    .internal_get_prototype_of(agent, gc.reborrow())
                    .unbind()?
                    .bind(gc.nogc())
                else {
                    return Ok(Value::Undefined);
                };

                parent
                    .unbind()
                    .internal_get(agent, property_key.get(agent), receiver, gc)
            }
        }
    }
    fn try_set<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        value: Value,
        receiver: Value,
        cache: Option<PropertyLookupCache>,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, SetResult<'gc>> {
        if let Some(callback) = self.get(agent).methods.and_then(|methods| methods.set) {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        ordinary_try_set(agent, self, property_key, value, receiver, cache, gc)
    }
    fn internal_set<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        value: Value,
        receiver: Value,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, bool> {
        if let Some(callback) = self.get(agent).methods.and_then(|methods| methods.set) {
            return callback(
                agent,
                self.unbind(),
                property_key.unbind(),
                value.unbind(),
                receiver.unbind(),
                gc,
            );
        }

        ordinary_set(agent, self.into(), property_key, value, receiver, gc)
    }
    fn try_delete<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, bool> {
        if let Some(callback) = self.get(agent).methods.and_then(|methods| methods.delete) {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        TryResult::Continue(match self.get_backing_object(agent) {
            Some(backing_object) => {
                ordinary_delete(agent, self.into(), backing_object, property_key, gc)
            }
            None => true,
        })
    }
    fn internal_delete<'gc>(
        self,
        agent: &mut Agent,
        property_key: PropertyKey,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, bool> {
        if let Some(callback) = self.get(agent).methods.and_then(|methods| methods.delete) {
            return callback(agent, self.unbind(), property_key.unbind(), gc);
        }

        Ok(unwrap_try(self.try_delete(
            agent,
            property_key,
            gc.into_nogc(),
        )))
    }
    fn try_own_property_keys<'gc>(
        self,
        agent: &mut Agent,
        gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, Vec<PropertyKey<'gc>>> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.own_property_keys)
        {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        TryResult::Continue(match self.get_backing_object(agent) {
            Some(backing_object) => ordinary_own_property_keys(agent, backing_object, gc),
            None => vec![],
        })
    }
    fn internal_own_property_keys<'gc>(
        self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, Vec<PropertyKey<'gc>>> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.own_property_keys)
        {
            return callback(agent, self.unbind(), gc);
        }

        Ok(unwrap_try(
            self.try_own_property_keys(agent, gc.into_nogc()),
        ))
    }
    fn try_prevent_extensions<'gc>(
        self,
        agent: &mut Agent,
        _gc: NoGcScope<'gc, '_>,
    ) -> TryResult<'gc, bool> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.prevent_extensions)
        {
            let _ = callback;
            return TryResult::Break(TryError::GcError);
        }

        TryResult::Continue(match self.get_backing_object(agent) {
            Some(backing_object) => ordinary_prevent_extensions(agent, backing_object),
            None => {
                self.internal_set_extensible(agent, false);
                true
            }
        })
    }
    fn internal_prevent_extensions<'gc>(
        self,
        agent: &mut Agent,
        gc: GcScope<'gc, '_>,
    ) -> JsResult<'gc, bool> {
        if let Some(callback) = self
            .get(agent)
            .methods
            .and_then(|methods| methods.prevent_extensions)
        {
            return callback(agent, self.unbind(), gc);
        }

        Ok(unwrap_try(
            self.try_prevent_extensions(agent, gc.into_nogc()),
        ))
    }
}

impl HeapMarkAndSweep for EmbedderObject<'static> {
    fn mark_values(&self, queues: &mut WorkQueues) {
        queues.embedder_objects.push(*self);
    }

    fn sweep_values(&mut self, compactions: &CompactionLists) {
        compactions.embedder_objects.shift_index(&mut self.0);
    }
}

impl HeapSweepWeakReference for EmbedderObject<'static> {
    fn sweep_weak_reference(self, compactions: &CompactionLists) -> Option<Self> {
        compactions
            .embedder_objects
            .shift_weak_index(self.0)
            .map(Self)
    }
}
