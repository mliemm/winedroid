use super::super::*;

fn map_library_name(library_name: &str) -> String {
    // cite: libcore System.c#System_mapLibraryName
    // cite: libcore jvm_md.h#JNI_LIB_PREFIX, JNI_LIB_SUFFIX
    format!("lib{library_name}.so")
}

fn unsatisfied_link_error_message(message: String) -> DexGeneratedException {
    DexGeneratedException {
        class_descriptor: "Ljava/lang/UnsatisfiedLinkError;".to_owned(),
        detail_message: Some(message),
    }
}

impl DexProgram {
    pub(super) fn system_load(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        self.system_load_result(invocation).ok().flatten()
    }

    pub(in crate::dex_run) fn system_load_result(
        &self,
        invocation: &DexInvocation,
    ) -> Result<Option<DexExecutionResult>> {
        // cite: libcore System.java#load
        // cite: libcore Runtime.java#load0
        let [value] = invocation.arguments.as_slice() else {
            return Ok(None);
        };
        if is_android_null_value(value) {
            return Ok(Some(self.null_pointer_exception_result()));
        }
        let DexValue::String(filename) = value else {
            return Ok(None);
        };
        if !filename.starts_with('/') {
            return Ok(Some(self.throw_library_error(format!(
                "Expecting an absolute path of the library: {filename}"
            ))));
        }
        #[cfg(any(
            all(target_arch = "aarch64", target_os = "macos"),
            all(target_arch = "x86_64", windows)
        ))]
        if let Some(package) = self.package_name.as_deref() {
            if let Some(soname) = crate::guest_app_paths::native_library_name(package, filename) {
                if let Some(result) = self.load_jni_library(soname) {
                    return self.native_load_result(soname, result).map(Some);
                }
            }
        }
        #[cfg(not(any(
            all(target_arch = "aarch64", target_os = "macos"),
            all(target_arch = "x86_64", windows)
        )))]
        let unavailable = {
            let primitive = "native library loader";
            crate::missing::record(
                primitive,
                &format!(
                    "FIXME: System.load cannot load a native library on this host\nlibrary: {filename}\nnext missing primitive: {primitive}"
                ),
            );
            format!(
                "dlopen failed: native library loading is not implemented on this host\nnext missing primitive: {primitive}"
            )
        };
        #[cfg(any(
            all(target_arch = "aarch64", target_os = "macos"),
            all(target_arch = "x86_64", windows)
        ))]
        let unavailable = format!("dlopen failed: library \"{filename}\" not found");
        Ok(Some(self.throw_library_error(unavailable)))
    }

    pub(super) fn system_load_library(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        self.system_load_library_result(invocation).ok().flatten()
    }

    pub(in crate::dex_run) fn system_load_library_result(
        &self,
        invocation: &DexInvocation,
    ) -> Result<Option<DexExecutionResult>> {
        // cite: libcore System.java#loadLibrary
        // cite: libcore Runtime.java#loadLibrary0, nativeLoad
        let [library_name] = invocation.arguments.as_slice() else {
            return Ok(None);
        };
        if is_android_null_value(library_name) {
            return Ok(Some(self.null_pointer_exception_result()));
        }
        let library_name = match library_name {
            DexValue::String(library_name) => library_name.as_ref(),
            _ => return Ok(None),
        };
        if library_name.contains('/') {
            return Ok(Some(DexExecutionResult::Throw(
                self.allocate_generated_exception(unsatisfied_link_error_message(format!(
                    "Directory separator should not appear in library name: {library_name}"
                ))),
            )));
        }
        if library_name.encode_utf16().count() > 240 {
            return Ok(Some(DexExecutionResult::Throw(
                self.allocate_generated_exception(DexGeneratedException {
                    class_descriptor: "Ljava/lang/IllegalArgumentException;".to_owned(),
                    detail_message: Some("name too long".to_owned()),
                }),
            )));
        }

        #[cfg(all(target_arch = "x86_64", windows))]
        if library_name.contains(['\\', ':', '\0']) {
            return Ok(Some(self.throw_library_error(format!(
                "Invalid library name: {library_name}"
            ))));
        }

        let soname = map_library_name(library_name);
        #[cfg(any(
            all(target_arch = "aarch64", target_os = "macos"),
            all(target_arch = "x86_64", windows)
        ))]
        if let Some(result) = self.load_jni_library(&soname) {
            return self.native_load_result(&soname, result).map(Some);
        }
        if self.installed_native_library_exists(&soname) {
            return Ok(None);
        }

        // cite: bionic dlfcn.cpp#dlopen_ext, __bionic_format_dlerror
        // cite: bionic linker.cpp#DL_OPEN_ERR
        Ok(Some(DexExecutionResult::Throw(
            self.allocate_generated_exception(unsatisfied_link_error_message(format!(
                "dlopen failed: library \"{soname}\" not found"
            ))),
        )))
    }

    fn throw_library_error(&self, message: String) -> DexExecutionResult {
        DexExecutionResult::Throw(
            self.allocate_generated_exception(unsatisfied_link_error_message(message)),
        )
    }

    #[cfg(any(
        all(target_arch = "aarch64", target_os = "macos"),
        all(target_arch = "x86_64", windows)
    ))]
    pub(in crate::dex_run) fn native_load_result(
        &self,
        soname: &str,
        result: Result<()>,
    ) -> Result<DexExecutionResult> {
        match result {
            Ok(()) => Ok(DexExecutionResult::Void),
            Err(error) => {
                trace::event("jni", format!("failed to load {soname}: {error}"));
                if error.missing_primitive().is_some() {
                    return Err(error);
                }
                Ok(self.throw_library_error(error.to_string()))
            }
        }
    }

    fn installed_native_library_exists(&self, soname: &str) -> bool {
        // cite: art java_vm_ext.cc#LoadNativeLibrary
        let Some(native_dir) = self
            .apk_path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(|app_dir| app_dir.join("native"))
        else {
            return false;
        };
        let Ok(abis) = std::fs::read_dir(native_dir) else {
            return false;
        };

        abis.flatten().any(|abi| abi.path().join(soname).is_file())
    }
}
