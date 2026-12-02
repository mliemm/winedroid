use super::*;

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct NativeMethod {
    class: String,
    name: String,
    signature: String,
}

impl From<&DexMethodId> for NativeMethod {
    fn from(method: &DexMethodId) -> Self {
        Self {
            class: method.class_descriptor.clone(),
            name: method.name.clone(),
            signature: method.proto.descriptor(),
        }
    }
}

impl DexProgram {
    pub(super) fn find_jni_method(
        &self,
        class: &str,
        name: &str,
        signature: &str,
        static_method: Option<bool>,
    ) -> Result<Option<(DexMethodId, u32)>> {
        // cite: art jni_internal.cc#FindMethod, RegisterNatives, GetMethodID
        let mut class = class.to_owned();
        let mut visited = HashSet::new();
        while visited.insert(class.clone()) {
            let Some(loaded) = self.load_class(&class) else {
                break;
            };
            let dex = &self.dex_files[loaded.dex_file_index];
            let mut non_native = None;
            for encoded in loaded
                .class_def
                .direct_methods
                .iter()
                .chain(&loaded.class_def.virtual_methods)
            {
                let method = dex.method(encoded.method_index)?;
                let flags = encoded.access_flags;
                if method.name != name || !method.proto.descriptor_is(signature) {
                    continue;
                }
                if let Some(expect_static) = static_method {
                    if (flags & DEX_ACC_STATIC != 0) == expect_static {
                        return Ok(Some((method.clone(), flags)));
                    }
                } else if flags & DEX_ACC_NATIVE != 0 {
                    return Ok(Some((method.clone(), flags)));
                } else {
                    non_native = Some((method.clone(), flags));
                }
            }
            if non_native.is_some() {
                return Ok(non_native);
            }
            if name == "<init>" {
                break;
            }
            let Some(parent) = loaded.class_def.superclass_descriptor.as_ref() else {
                break;
            };
            class.clone_from(parent);
        }
        Ok(None)
    }
}

pub(super) fn jni_short_name(class_descriptor: &str, method: &str) -> String {
    // cite: art descriptors_names.cc#GetJniShortName
    let class_name = class_descriptor
        .strip_prefix('L')
        .and_then(|name| name.strip_suffix(';'))
        .unwrap_or(class_descriptor);
    format!(
        "Java_{}_{}",
        mangle_for_jni(class_name),
        mangle_for_jni(method)
    )
}

pub(super) fn jni_long_name(short_name: &str, parameters: &[String]) -> String {
    // cite: art art_method.cc#JniLongName
    format!("{short_name}__{}", mangle_for_jni(&parameters.concat()))
}

fn mangle_for_jni(text: &str) -> String {
    // cite: art descriptors_names.cc#MangleForJni
    let mut result = String::new();
    for unit in text.encode_utf16() {
        match unit {
            0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a => result.push(char::from(unit as u8)),
            0x2e | 0x2f => result.push('_'),
            0x5f => result.push_str("_1"),
            0x3b => result.push_str("_2"),
            0x5b => result.push_str("_3"),
            _ => result.push_str(&format!("_0{unit:04x}")),
        }
    }
    result
}

pub(super) fn valid_version(version: i32) -> bool {
    // cite: art java_vm_ext.cc#IsBadJniVersion
    matches!(version, 0x10002 | 0x10004 | 0x10006)
}
