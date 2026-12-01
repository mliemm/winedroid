use super::super::*;

use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct KevaStore {
    repos: HashMap<String, i64>,
    next_handle: i64,
    values: HashMap<(i64, String), DexValue>,
}

thread_local! {
    static KEVA: RefCell<KevaStore> = RefCell::new(KevaStore::default());
}

fn keva_repo_handle(name: &str) -> i64 {
    KEVA.with(|store| {
        let mut store = store.borrow_mut();
        if let Some(handle) = store.repos.get(name) {
            return *handle;
        }
        store.next_handle += 1;
        let handle = store.next_handle;
        store.repos.insert(name.to_owned(), handle);
        handle
    })
}

fn keva_key(handle: i64, key: &str) -> (i64, String) {
    (handle, key.to_owned())
}

fn keva_get(handle: i64, key: &str) -> Option<DexValue> {
    KEVA.with(|store| store.borrow().values.get(&keva_key(handle, key)).cloned())
}

fn keva_put(handle: i64, key: &str, value: DexValue) {
    KEVA.with(|store| {
        store
            .borrow_mut()
            .values
            .insert(keva_key(handle, key), value);
    });
}

fn keva_remove(handle: i64, key: &str) {
    KEVA.with(|store| {
        store.borrow_mut().values.remove(&keva_key(handle, key));
    });
}

fn keva_clear(handle: i64) {
    KEVA.with(|store| {
        store
            .borrow_mut()
            .values
            .retain(|(repo, _), _| *repo != handle);
    });
}

fn keva_keys(handle: i64) -> Vec<String> {
    KEVA.with(|store| {
        store
            .borrow()
            .values
            .keys()
            .filter(|(repo, _)| *repo == handle)
            .map(|(_, key)| key.clone())
            .collect()
    })
}

fn keva_string_argument(value: &DexValue) -> Option<String> {
    match value {
        DexValue::String(value) => Some(value.to_string()),
        DexValue::Object(object) if object.class_descriptor.as_ref() == "Ljava/lang/String;" => {
            Some(object.id.to_string())
        }
        _ => None,
    }
}

fn keva_normalized_arguments(
    method: &DexMethodId,
    arguments: &[DexValue],
) -> Option<Vec<DexValue>> {
    let parameters = &method.proto.parameters;
    if arguments.len() == parameters.len() + 1 {
        return Some(arguments.to_vec());
    }

    let mut normalized = Vec::with_capacity(parameters.len() + 1);
    normalized.push(arguments.first()?.clone());
    let mut index = 1;
    for parameter in parameters {
        normalized.push(arguments.get(index)?.clone());
        index += if parameter == "J" || parameter == "D" {
            2
        } else {
            1
        };
    }

    Some(normalized)
}

impl DexProgram {
    pub(super) fn invoke_keva_builtin(
        &self,
        method: &DexMethodId,
        invocation: Option<&DexInvocation>,
    ) -> Option<DexExecutionResult> {
        if method.class_descriptor != "Lcom/bytedance/keva/KevaImpl;" {
            return None;
        }

        let invocation = invocation?;
        let normalized = keva_normalized_arguments(method, invocation.arguments.as_slice())?;
        let arguments = normalized.as_slice();

        if method.name == "initialize" && method.proto.descriptor_is("(Ljava/lang/String;)V") {
            return Some(DexExecutionResult::Void);
        }

        if method.name == "loadRepo" && method.proto.descriptor_is("(Ljava/lang/String;IZ)J") {
            let name = keva_string_argument(arguments.get(1)?)?;
            return Some(DexExecutionResult::Value(DexValue::Long(keva_repo_handle(
                &name,
            ))));
        }

        if method.name == "loadRepoWithPath"
            && method
                .proto
                .descriptor_is("(Ljava/lang/String;Ljava/lang/String;I)J")
        {
            let name = keva_string_argument(arguments.get(2)?)?;
            return Some(DexExecutionResult::Value(DexValue::Long(keva_repo_handle(
                &name,
            ))));
        }

        if method.name == "contains" && method.proto.descriptor_is("(JLjava/lang/String;J)Z") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let present = keva_get(*handle, &key).is_some();
            return Some(DexExecutionResult::Int(i32::from(present)));
        }

        if method.name == "fetchBoolean" && method.proto.descriptor_is("(JLjava/lang/String;JZ)Z") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = match arguments.get(4)? {
                DexValue::Int(value) => *value,
                _ => return None,
            };
            let value = match keva_get(*handle, &key) {
                Some(DexValue::Int(value)) => value,
                _ => fallback,
            };
            return Some(DexExecutionResult::Int(value));
        }

        if method.name == "fetchInt" && method.proto.descriptor_is("(JLjava/lang/String;JI)I") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = match arguments.get(4)? {
                DexValue::Int(value) => *value,
                _ => return None,
            };
            let value = match keva_get(*handle, &key) {
                Some(DexValue::Int(value)) => value,
                _ => fallback,
            };
            return Some(DexExecutionResult::Int(value));
        }

        if method.name == "fetchLong" && method.proto.descriptor_is("(JLjava/lang/String;JJ)J") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = match arguments.get(4)? {
                DexValue::Long(value) => *value,
                _ => return None,
            };
            let value = match keva_get(*handle, &key) {
                Some(DexValue::Long(value)) => value,
                _ => fallback,
            };
            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.name == "fetchString"
            && method
                .proto
                .descriptor_is("(JLjava/lang/String;JLjava/lang/String;)Ljava/lang/String;")
        {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = arguments.get(4)?.clone();
            let value = keva_get(*handle, &key).unwrap_or(fallback);
            return Some(DexExecutionResult::Value(value));
        }

        if method.name == "fetchDouble" && method.proto.descriptor_is("(JLjava/lang/String;JD)D") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = match arguments.get(4)? {
                DexValue::Long(value) => *value,
                _ => return None,
            };
            let value = match keva_get(*handle, &key) {
                Some(DexValue::Long(value)) => value,
                _ => fallback,
            };
            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.name == "fetchFloat" && method.proto.descriptor_is("(JLjava/lang/String;JF)F") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = match arguments.get(4)? {
                DexValue::Float(value) => *value,
                _ => return None,
            };
            let value = match keva_get(*handle, &key) {
                Some(DexValue::Float(value)) => value,
                _ => fallback,
            };
            return Some(DexExecutionResult::Value(DexValue::Float(value)));
        }

        if method.name == "fetchBytes" && method.proto.descriptor_is("(JLjava/lang/String;J[BI)[B")
        {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = arguments.get(4)?.clone();
            let value = keva_get(*handle, &key).unwrap_or(fallback);
            return Some(DexExecutionResult::Value(value));
        }

        if method.name == "fetchStringArray"
            && method
                .proto
                .descriptor_is("(JLjava/lang/String;J[Ljava/lang/String;I)[Ljava/lang/String;")
        {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let fallback = arguments.get(4)?.clone();
            let value = keva_get(*handle, &key).unwrap_or(fallback);
            return Some(DexExecutionResult::Value(value));
        }

        if method.name == "storeBoolean" && method.proto.descriptor_is("(JLjava/lang/String;JZ)J") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "storeInt" && method.proto.descriptor_is("(JLjava/lang/String;JI)J") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "storeLong" && method.proto.descriptor_is("(JLjava/lang/String;JJ)J") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "storeString"
            && method
                .proto
                .descriptor_is("(JLjava/lang/String;JLjava/lang/String;)J")
        {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "storeDouble" && method.proto.descriptor_is("(JLjava/lang/String;JD)J") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "storeFloat" && method.proto.descriptor_is("(JLjava/lang/String;JF)J") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "storeBytes" && method.proto.descriptor_is("(JLjava/lang/String;J[BI)J") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "storeStringArray"
            && method
                .proto
                .descriptor_is("(JLjava/lang/String;J[Ljava/lang/String;I)J")
        {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            let value = arguments.get(4)?.clone();
            keva_put(*handle, &key, value);
            return Some(DexExecutionResult::Value(DexValue::Long(0)));
        }

        if method.name == "erase" && method.proto.descriptor_is("(JLjava/lang/String;J)V") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let key = keva_string_argument(arguments.get(2)?)?;
            keva_remove(*handle, &key);
            return Some(DexExecutionResult::Void);
        }

        if method.name == "delete" && method.proto.descriptor_is("(Ljava/lang/String;)Z") {
            let key = keva_string_argument(arguments.get(1)?)?;
            let handles: Vec<i64> =
                KEVA.with(|store| store.borrow().repos.values().copied().collect());
            for handle in handles {
                keva_remove(handle, &key);
            }
            return Some(DexExecutionResult::Int(1));
        }

        if method.name == "clear" && method.proto.descriptor_is("(J)V") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            keva_clear(*handle);
            return Some(DexExecutionResult::Void);
        }

        if method.name == "fetchAllKey" && method.proto.descriptor_is("(JLjava/util/Set;)V") {
            let DexValue::Long(handle) = arguments.get(1)? else {
                return None;
            };
            let keys = keva_keys(*handle);
            let target = arguments.get(2)?.clone();
            for key in keys {
                let add = DexInvocation {
                    arguments: smallvec::smallvec![
                        target.clone(),
                        DexValue::String(std::rc::Rc::from(key)),
                    ],
                    ..invocation.clone()
                };
                self.java_add_set_value(&add, 0).ok()?;
            }
            return Some(DexExecutionResult::Void);
        }

        if matches!(
            method.name.as_str(),
            "dump" | "rebuildValueMap" | "eraseUnusedChunk" | "checkReportException"
        ) {
            return Some(DexExecutionResult::Void);
        }

        if method.name == "protectPortingInterProcess"
            && method.proto.descriptor_is("(Ljava/lang/String;ZI)I")
        {
            return Some(DexExecutionResult::Int(0));
        }

        None
    }
}
