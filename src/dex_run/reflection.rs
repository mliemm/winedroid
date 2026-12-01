use super::*;

impl DexProgram {
    pub(super) fn class_for_name(
        &self,
        invocation: &DexInvocation,
        depth: usize,
    ) -> Result<DexExecutionResult> {
        if invocation.arguments.len() != 1 {
            return Err(WinedroidError::new(format!(
                "Class.forName expected 1 argument, got {}",
                invocation.arguments.len()
            )));
        }

        // cite: art java_lang_Class.cc#Class_classForName
        if matches!(invocation.arguments[0], DexValue::Null | DexValue::Int(0)) {
            return Ok(DexExecutionResult::Throw(
                self.allocate_generated_exception(DexGeneratedException {
                    class_descriptor: "Ljava/lang/NullPointerException;".to_owned(),
                    detail_message: None,
                }),
            ));
        }

        let DexValue::String(class_name) = &invocation.arguments[0] else {
            return Err(WinedroidError::new("Class.forName name is not a String"));
        };

        self.class_for_name_result(class_name, true, false, depth)
    }

    pub(super) fn class_for_name_with_loader(
        &self,
        invocation: &DexInvocation,
        depth: usize,
    ) -> Result<DexExecutionResult> {
        if invocation.arguments.len() != 3 {
            return Err(WinedroidError::new(format!(
                "Class.forName with loader expected 3 arguments, got {}",
                invocation.arguments.len()
            )));
        }

        // cite: art java_lang_Class.cc#Class_classForName
        if matches!(invocation.arguments[0], DexValue::Null | DexValue::Int(0)) {
            return Ok(DexExecutionResult::Throw(
                self.allocate_generated_exception(DexGeneratedException {
                    class_descriptor: "Ljava/lang/NullPointerException;".to_owned(),
                    detail_message: None,
                }),
            ));
        }

        let DexValue::String(class_name) = &invocation.arguments[0] else {
            return Err(WinedroidError::new("Class.forName name is not a String"));
        };
        let DexValue::Int(initialize) = invocation.arguments[1] else {
            return Err(WinedroidError::new(
                "Class.forName initialize argument is not boolean-compatible",
            ));
        };
        let bootstrap_only = match &invocation.arguments[2] {
            DexValue::Null | DexValue::Int(0) => true,
            DexValue::Reference(loader)
                if loader.as_ref() == "Ljava/lang/ClassLoader;.bootstrap" =>
            {
                true
            }
            DexValue::Reference(loader) if loader.as_ref() == "Ljava/lang/ClassLoader;.app" => {
                false
            }
            DexValue::Object(_) | DexValue::Reference(_) => {
                return Err(WinedroidError::new(
                    "Class.forName custom ClassLoader dispatch is not implemented yet\nnext missing primitive: Class.forName custom ClassLoader dispatch",
                ));
            }
            DexValue::Uninitialized
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => {
                return Err(WinedroidError::new(
                    "Class.forName loader argument is not a ClassLoader",
                ));
            }
        };

        self.class_for_name_result(class_name, initialize != 0, bootstrap_only, depth)
    }

    fn class_for_name_result(
        &self,
        class_name: &str,
        initialize: bool,
        bootstrap_only: bool,
        depth: usize,
    ) -> Result<DexExecutionResult> {
        // cite: art java_lang_Class.cc#Class_classForName
        // cite: art descriptors_names.cc#IsValidBinaryClassName, DotToDescriptor
        let Some(descriptor) = class_for_name_descriptor(class_name) else {
            return Ok(DexExecutionResult::Throw(
                self.allocate_generated_exception(DexGeneratedException {
                    class_descriptor: "Ljava/lang/ClassNotFoundException;".to_owned(),
                    detail_message: Some(format!("Invalid name: {class_name}")),
                }),
            ));
        };
        let Some(class_reference) =
            self.class_reference_for_descriptor(&descriptor, bootstrap_only)
        else {
            return Ok(DexExecutionResult::Throw(
                self.allocate_generated_exception(DexGeneratedException {
                    class_descriptor: "Ljava/lang/ClassNotFoundException;".to_owned(),
                    detail_message: Some(class_name.to_string()),
                }),
            ));
        };

        if initialize {
            let descriptor =
                class_reference_descriptor_from_value(&class_reference).ok_or_else(|| {
                    WinedroidError::new("Class.forName produced an invalid Class reference")
                })?;
            match self.ensure_class_initialized(descriptor, depth + 1)? {
                ClassInitializationResult::Complete => {}
                ClassInitializationResult::Throw(exception) => {
                    return Ok(DexExecutionResult::Throw(exception));
                }
                ClassInitializationResult::Parked(mut execution) => {
                    execution.replace_void_result_after_current_steps(class_reference);
                    return Ok(DexExecutionResult::Parked(execution));
                }
            }
        }

        Ok(DexExecutionResult::Value(class_reference))
    }

    pub(super) fn class_loader_load_class(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let bootstrap_only = match &invocation.arguments[0] {
            DexValue::Reference(loader)
                if loader.as_ref() == "Ljava/lang/ClassLoader;.bootstrap" =>
            {
                true
            }
            DexValue::Reference(loader) if loader.as_ref() == "Ljava/lang/ClassLoader;.app" => {
                false
            }
            DexValue::Object(_) | DexValue::Reference(_) => return None,
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        };
        let DexValue::String(class_name) = &invocation.arguments[1] else {
            if matches!(invocation.arguments[1], DexValue::Null | DexValue::Int(0)) {
                return Some(DexExecutionResult::Throw(
                    self.allocate_generated_exception(DexGeneratedException {
                        class_descriptor: "Ljava/lang/NullPointerException;".to_owned(),
                        detail_message: None,
                    }),
                ));
            }
            return None;
        };

        // cite: libcore ClassLoader.java#loadClass
        let class_reference = class_for_name_descriptor(class_name)
            .filter(|_| !class_name.starts_with('['))
            .and_then(|descriptor| {
                self.class_reference_for_descriptor(&descriptor, bootstrap_only)
            });
        if let Some(class_reference) = class_reference {
            return Some(DexExecutionResult::Value(class_reference));
        }

        Some(DexExecutionResult::Throw(
            self.allocate_generated_exception(DexGeneratedException {
                class_descriptor: "Ljava/lang/ClassNotFoundException;".to_owned(),
                detail_message: Some(class_name.to_string()),
            }),
        ))
    }

    pub(super) fn class_get_class_loader(&self, invocation: &DexInvocation) -> Option<DexValue> {
        if invocation.arguments.len() != 1 {
            return None;
        }

        let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;

        // cite: libcore Class.java#getClassLoader
        if is_primitive_descriptor(descriptor) {
            return Some(DexValue::Null);
        }

        let bootstrap_loader = self.class_descriptor_uses_bootstrap_loader(descriptor)?;

        Some(DexValue::Reference(std::rc::Rc::from(
            if bootstrap_loader {
                "Ljava/lang/ClassLoader;.bootstrap"
            } else {
                "Ljava/lang/ClassLoader;.app"
            },
        )))
    }

    fn class_reference_for_descriptor(
        &self,
        descriptor: &str,
        bootstrap_only: bool,
    ) -> Option<DexValue> {
        if !self.class_descriptor_available_to_loader(descriptor, bootstrap_only) {
            return None;
        }

        Some(DexValue::Reference(std::rc::Rc::from(format!(
            "Ljava/lang/Class;:{descriptor}"
        ))))
    }

    fn class_descriptor_available_to_loader(&self, descriptor: &str, bootstrap_only: bool) -> bool {
        if let Some(component) = descriptor.strip_prefix('[') {
            if is_primitive_descriptor(component) {
                return component != "V";
            }
            return self.class_descriptor_available_to_loader(component, bootstrap_only);
        }

        is_bootstrap_class_descriptor(descriptor)
            || (!bootstrap_only && self.load_class(descriptor).is_some())
    }

    pub(in crate::dex_run) fn class_resolvable_for_new_instance(&self, descriptor: &str) -> bool {
        // cite: art class_linker.cc#DoResolveType, FindClass
        self.load_class(descriptor).is_some()
            || is_bootstrap_class_descriptor(descriptor)
            || is_boot_class_path_package_descriptor(descriptor)
    }

    fn class_descriptor_uses_bootstrap_loader(&self, descriptor: &str) -> Option<bool> {
        if let Some(component) = descriptor.strip_prefix('[') {
            if is_primitive_descriptor(component) {
                return Some(true);
            }
            return self.class_descriptor_uses_bootstrap_loader(component);
        }

        if self.load_class(descriptor).is_some() {
            return Some(false);
        }
        is_bootstrap_class_descriptor(descriptor).then_some(true)
    }

    // cite: art class.cc#Class::IsInSamePackage
    fn class_descriptors_share_runtime_package(&self, left: &str, right: &str) -> bool {
        let Some(left_bootstrap_loader) = self.class_descriptor_uses_bootstrap_loader(left) else {
            return false;
        };
        let Some(right_bootstrap_loader) = self.class_descriptor_uses_bootstrap_loader(right)
        else {
            return false;
        };
        if left_bootstrap_loader != right_bootstrap_loader {
            return false;
        }

        let left_package = left
            .rsplit_once('/')
            .map(|(package, _)| package)
            .unwrap_or("");
        let right_package = right
            .rsplit_once('/')
            .map(|(package, _)| package)
            .unwrap_or("");
        left_package == right_package
    }

    // cite: art reflection.cc#VerifyAccess
    fn class_new_instance_constructor_accessible(
        &self,
        declaring_class: &str,
        access_flags: u32,
        caller_class: &str,
    ) -> bool {
        if access_flags & JAVA_ACC_PUBLIC != 0 || declaring_class == caller_class {
            return true;
        }
        if access_flags & JAVA_ACC_PRIVATE != 0 {
            return false;
        }

        self.class_descriptors_share_runtime_package(declaring_class, caller_class)
    }

    pub(super) fn class_new_instance(
        &self,
        invocation: &DexInvocation,
        caller_descriptor: Option<&str>,
        depth: usize,
    ) -> Result<DexExecutionResult> {
        if invocation.arguments.len() != 1 {
            return Err(WinedroidError::new(format!(
                "Class.newInstance expected 1 argument, got {}",
                invocation.arguments.len()
            )));
        }

        // cite: art entrypoint_utils-inl.h#FindMethodToCall
        if matches!(invocation.arguments[0], DexValue::Null | DexValue::Int(0)) {
            return Ok(DexExecutionResult::Throw(
                self.allocate_generated_exception(DexGeneratedException {
                    class_descriptor: "Ljava/lang/NullPointerException;".to_owned(),
                    detail_message: None,
                }),
            ));
        }

        let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])
            .ok_or_else(|| WinedroidError::new("Class.newInstance receiver is not a Class"))?;
        let pretty_class = class_new_instance_pretty_class(descriptor)?;
        let loaded_class = self.load_class(descriptor);

        // cite: art java_lang_Class.cc#Class_newInstance
        if is_primitive_descriptor(descriptor) || descriptor.starts_with('[') {
            return Ok(self.class_new_instance_failure(
                "Ljava/lang/InstantiationException;",
                format!("{pretty_class} cannot be instantiated"),
            ));
        }

        if loaded_class.is_none() {
            return match bootstrap_new_instance_kind(descriptor) {
                Some(BootstrapNewInstanceKind::Abstract) => {
                    Ok(self.class_new_instance_failure(
                        "Ljava/lang/InstantiationException;",
                        format!("{pretty_class} cannot be instantiated"),
                    ))
                }
                Some(BootstrapNewInstanceKind::MissingZeroArgumentConstructor) => {
                    Ok(self.class_new_instance_failure(
                        "Ljava/lang/InstantiationException;",
                        format!("{pretty_class} has no zero argument constructor"),
                    ))
                }
                Some(BootstrapNewInstanceKind::PublicZeroArgumentConstructor) => {
                    if descriptor == "Ljava/lang/String;" {
                        // cite: art java_lang_Class.cc#Class_newInstance
                        Ok(DexExecutionResult::Value(DexValue::String(
                            std::rc::Rc::from(""),
                        )))
                    } else {
                        self.class_new_instance_bootstrap(descriptor, depth)
                    }
                }
                None => Err(WinedroidError::new(format!(
                    "Class.newInstance bootstrap class metadata is not implemented yet\nclass: {descriptor}\nnext missing primitive: Class.newInstance class metadata {descriptor}"
                ))),
            };
        }

        let access_flags = loaded_class
            .as_ref()
            .map(|loaded| loaded.class_def.access_flags)
            .ok_or_else(|| WinedroidError::new("Class.newInstance lost loaded class metadata"))?;

        // cite: art java_lang_Class.cc#Class_newInstance
        if access_flags & (JAVA_ACC_INTERFACE | JAVA_ACC_ABSTRACT) != 0 {
            return Ok(self.class_new_instance_failure(
                "Ljava/lang/InstantiationException;",
                format!("{pretty_class} cannot be instantiated"),
            ));
        }

        // cite: art class-inl.h#Class::CanAccess
        // cite: art java_lang_Class.cc#Class_newInstance
        if access_flags & JAVA_ACC_PUBLIC == 0 {
            let caller_descriptor = caller_descriptor.ok_or_else(|| {
                WinedroidError::new(format!(
                    "Class.newInstance cannot check access without the Java caller\nclass: {descriptor}"
                ))
            })?;
            if !self.class_descriptors_share_runtime_package(descriptor, caller_descriptor) {
                return Ok(self.class_new_instance_failure(
                    "Ljava/lang/IllegalAccessException;",
                    format!(
                        "{pretty_class} is not accessible from {}",
                        class_new_instance_pretty_class(caller_descriptor)?
                    ),
                ));
            }
        }

        let constructor_method = DexMethodId {
            class_descriptor: descriptor.to_owned(),
            name: "<init>".to_owned(),
            proto: crate::dex::DexProto {
                shorty: "V".to_owned(),
                return_type: "V".to_owned(),
                parameters: Vec::new(),
            },
        };

        // cite: art class.cc#Class::GetDeclaredConstructor
        // cite: art java_lang_Class.cc#Class_newInstance
        let Some(constructor) = self.resolve_exact_method(&constructor_method)? else {
            return Ok(self.class_new_instance_failure(
                "Ljava/lang/InstantiationException;",
                format!("{pretty_class} has no zero argument constructor"),
            ));
        };

        let receiver = self.allocate_object(descriptor.to_owned());

        // cite: art reflection.cc#VerifyAccess
        // cite: art java_lang_Class.cc#Class_newInstance
        if constructor.encoded_method.access_flags & JAVA_ACC_PUBLIC == 0 {
            let caller_descriptor = caller_descriptor.ok_or_else(|| {
                WinedroidError::new(format!(
                    "Class.newInstance cannot check constructor access without the Java caller\nclass: {descriptor}"
                ))
            })?;
            if !self.class_new_instance_constructor_accessible(
                descriptor,
                constructor.encoded_method.access_flags,
                caller_descriptor,
            ) {
                return Ok(self.class_new_instance_failure(
                    "Ljava/lang/IllegalAccessException;",
                    format!(
                        "void {}.<init>() is not accessible from {}",
                        descriptor_to_pretty_name(descriptor).ok_or_else(|| {
                            WinedroidError::new(format!(
                                "Class.newInstance target descriptor is invalid\ndescriptor: {descriptor}"
                            ))
                        })?,
                        class_new_instance_pretty_class(caller_descriptor)?
                    ),
                ));
            }
        }

        // cite: art java_lang_Class.cc#Class_newInstance
        match self.ensure_class_initialized(descriptor, depth + 1)? {
            ClassInitializationResult::Complete => {}
            ClassInitializationResult::Throw(exception) => {
                return Ok(DexExecutionResult::Throw(exception));
            }
            ClassInitializationResult::Parked(mut execution) => {
                self.append_parked_runtime_action(
                    &mut execution,
                    ParkedRuntimeAction::InvokeExactVoid {
                        method: constructor_method,
                        arguments: vec![receiver.clone()],
                    },
                );
                execution.replace_void_result_after_current_steps(receiver);
                return Ok(DexExecutionResult::Parked(execution));
            }
        }
        let result = self.execute_method(
            None,
            &constructor,
            Some(std::slice::from_ref(&receiver)),
            depth + 1,
        )?;

        // cite: libcore Class.java#newInstance
        match result {
            DexExecutionResult::Void => Ok(DexExecutionResult::Value(receiver)),
            DexExecutionResult::Throw(exception) => Ok(DexExecutionResult::Throw(exception)),
            DexExecutionResult::Parked(mut execution) => {
                execution.replace_void_result_after_current_steps(receiver);
                Ok(DexExecutionResult::Parked(execution))
            }
            DexExecutionResult::Int(_) | DexExecutionResult::Value(_) => Err(WinedroidError::new(
                "Class.newInstance constructor returned a value",
            )),
        }
    }

    fn class_new_instance_bootstrap(
        &self,
        descriptor: &str,
        depth: usize,
    ) -> Result<DexExecutionResult> {
        let constructor = DexMethodId {
            class_descriptor: descriptor.to_owned(),
            name: "<init>".to_owned(),
            proto: crate::dex::DexProto {
                shorty: "V".to_owned(),
                return_type: "V".to_owned(),
                parameters: Vec::new(),
            },
        };
        // cite: art java_lang_Class.cc#Class_newInstance
        let receiver = self.allocate_object(descriptor.to_owned());
        let invocation = DexInvocation {
            kind: DexInvokeKind::Direct,
            range: false,
            method_index: 0,
            argument_registers: std::iter::once(0).collect(),
            arguments: std::iter::once(receiver.clone()).collect(),
        };
        match self.ensure_class_initialized(descriptor, depth + 1)? {
            ClassInitializationResult::Complete => {}
            ClassInitializationResult::Throw(exception) => {
                return Ok(DexExecutionResult::Throw(exception));
            }
            ClassInitializationResult::Parked(mut execution) => {
                self.append_parked_runtime_action(
                    &mut execution,
                    ParkedRuntimeAction::InvokeBuiltinVoid {
                        method: constructor,
                        invocation,
                    },
                );
                execution.replace_void_result_after_current_steps(receiver);
                return Ok(DexExecutionResult::Parked(execution));
            }
        }
        match self.invoke_builtin_method(&constructor, Some(&invocation)) {
            Some(DexExecutionResult::Void) => Ok(DexExecutionResult::Value(receiver)),
            None => Err(WinedroidError::new(format!(
                "Class.newInstance bootstrap constructor metadata is not implemented yet\nclass: {descriptor}\nnext missing primitive: Class.newInstance constructor metadata {descriptor}"
            ))),
            Some(DexExecutionResult::Throw(exception)) => Ok(DexExecutionResult::Throw(exception)),
            Some(DexExecutionResult::Parked(mut execution)) => {
                execution.replace_void_result_after_current_steps(receiver);
                Ok(DexExecutionResult::Parked(execution))
            }
            Some(DexExecutionResult::Int(_) | DexExecutionResult::Value(_)) => Err(
                WinedroidError::new("Class.newInstance bootstrap constructor returned a value"),
            ),
        }
    }

    fn class_new_instance_failure(
        &self,
        class_descriptor: &str,
        detail_message: String,
    ) -> DexExecutionResult {
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: class_descriptor.to_owned(),
            detail_message: Some(detail_message),
        }))
    }

    pub(super) fn reflect_array_new_instance(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexValue> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let component_descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;
        if component_descriptor == "V" {
            return None;
        }

        let DexValue::Int(length) = invocation.arguments[1] else {
            return None;
        };

        self.allocate_array(format!("[{component_descriptor}"), length)
    }

    // cite: libcore Array.java#getLength
    pub(super) fn reflect_array_get_length(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        let [array] = invocation.arguments.as_slice() else {
            return None;
        };
        let Some(descriptor) = value_class_descriptor(array) else {
            return self.reflect_array_bad_array(array);
        };
        if !descriptor.starts_with('[') {
            return self.reflect_array_bad_array(array);
        }
        let length = self.array_length(array)?;

        Some(DexExecutionResult::Int(length))
    }

    // cite: libcore Array.java#get
    pub(super) fn reflect_array_get(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        let [array, index] = invocation.arguments.as_slice() else {
            return None;
        };
        let DexValue::Int(index) = index else {
            return None;
        };
        let Some(descriptor) = value_class_descriptor(array) else {
            return self.reflect_array_bad_array(array);
        };
        let Some(component) = array_component_descriptor(descriptor) else {
            return self.reflect_array_bad_array(array);
        };
        let length = self.array_length(array)?;
        if *index < 0 || *index >= length {
            return Some(self.reflect_array_index_out_of_bounds(*index, length));
        }
        let value = self.read_array_value(array, *index)?;
        if component.starts_with('L') || component.starts_with('[') {
            return Some(DexExecutionResult::Value(value));
        }

        Some(DexExecutionResult::Value(box_primitive_value(
            component, value,
        )?))
    }

    // cite: libcore Array.java#getBoolean, getByte, getChar, getShort, getInt, getLong, getFloat, getDouble
    pub(super) fn reflect_array_get_primitive(
        &self,
        invocation: &DexInvocation,
        primitive: ReflectArrayPrimitive,
    ) -> Option<DexExecutionResult> {
        let [array, index] = invocation.arguments.as_slice() else {
            return None;
        };
        let DexValue::Int(index) = index else {
            return None;
        };
        let Some(descriptor) = value_class_descriptor(array) else {
            return self.reflect_array_bad_array(array);
        };
        let Some(component) = array_component_descriptor(descriptor) else {
            return self.reflect_array_bad_array(array);
        };
        if !primitive.reads_component(component) {
            return self.reflect_array_bad_array(array);
        }
        let length = self.array_length(array)?;
        if *index < 0 || *index >= length {
            return Some(self.reflect_array_index_out_of_bounds(*index, length));
        }
        let value = self.read_array_value(array, *index)?;
        let number = reflect_array_number(component, &value)?;

        Some(primitive.result(number))
    }

    // cite: libcore Array.java#set
    pub(super) fn reflect_array_set(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        let [array, index, value] = invocation.arguments.as_slice() else {
            return None;
        };
        let DexValue::Int(index) = index else {
            return None;
        };
        let Some(descriptor) = value_class_descriptor(array) else {
            return self.reflect_array_bad_array(array);
        };
        let Some(component) = array_component_descriptor(descriptor) else {
            return self.reflect_array_bad_array(array);
        };
        let length = self.array_length(array)?;
        if *index < 0 || *index >= length {
            return Some(self.reflect_array_index_out_of_bounds(*index, length));
        }
        if component.starts_with('L') || component.starts_with('[') {
            if !matches!(value, DexValue::Null) && !self.value_matches_type(value, component) {
                return self.reflect_array_bad_array(array);
            }
            self.write_array_value(array, *index, value.clone())?;

            return Some(DexExecutionResult::Void);
        }
        if matches!(value, DexValue::Null) {
            return Some(self.reflect_array_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some("Primitive array can't take null values.".to_owned()),
            ));
        }
        let Some((primitive, number)) = reflect_array_boxed_number(value) else {
            return Some(DexExecutionResult::Void);
        };
        if !primitive.writes_component(component) {
            return self.reflect_array_bad_array(array);
        }
        let stored = reflect_array_stored_value(component, number)?;
        self.write_array_value(array, *index, stored)?;

        Some(DexExecutionResult::Void)
    }

    // cite: libcore Array.java#setBoolean, setByte, setChar, setShort, setInt, setLong, setFloat, setDouble
    pub(super) fn reflect_array_set_primitive(
        &self,
        invocation: &DexInvocation,
        primitive: ReflectArrayPrimitive,
    ) -> Option<DexExecutionResult> {
        let [array, index, value] = invocation.arguments.as_slice() else {
            return None;
        };
        let DexValue::Int(index) = index else {
            return None;
        };
        let Some(descriptor) = value_class_descriptor(array) else {
            return self.reflect_array_bad_array(array);
        };
        let Some(component) = array_component_descriptor(descriptor) else {
            return self.reflect_array_bad_array(array);
        };
        if !primitive.writes_component(component) {
            return self.reflect_array_bad_array(array);
        }
        let length = self.array_length(array)?;
        if *index < 0 || *index >= length {
            return Some(self.reflect_array_index_out_of_bounds(*index, length));
        }
        let number = primitive.number(value)?;
        let stored = reflect_array_stored_value(component, number)?;
        self.write_array_value(array, *index, stored)?;

        Some(DexExecutionResult::Void)
    }

    fn reflect_array_index_out_of_bounds(&self, index: i32, length: i32) -> DexExecutionResult {
        // cite: art common_throws.cc#ThrowArrayIndexOutOfBoundsException
        self.reflect_array_throw(
            "Ljava/lang/ArrayIndexOutOfBoundsException;",
            Some(format!("length={length}; index={index}")),
        )
    }

    // cite: libcore Array.java#badArray, notAnArray, incompatibleType
    fn reflect_array_bad_array(&self, array: &DexValue) -> Option<DexExecutionResult> {
        if matches!(array, DexValue::Null) {
            return Some(self.reflect_array_throw(
                "Ljava/lang/NullPointerException;",
                Some("array == null".to_owned()),
            ));
        }
        let descriptor = value_class_descriptor(array)?;
        let class_name = self.class_to_string_descriptor(descriptor)?;
        if descriptor.starts_with('[') {
            return Some(self.reflect_array_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some(format!("Array has incompatible type: {class_name}")),
            ));
        }

        Some(self.reflect_array_throw(
            "Ljava/lang/IllegalArgumentException;",
            Some(format!("Not an array: {class_name}")),
        ))
    }

    fn reflect_array_throw(
        &self,
        class_descriptor: &str,
        detail_message: Option<String>,
    ) -> DexExecutionResult {
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: class_descriptor.to_owned(),
            detail_message,
        }))
    }

    pub(super) fn class_get_superclass(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let descriptor = class_reference_descriptor(invocation)?;

        if descriptor == "Ljava/lang/Object;" {
            return Some(DexValue::Null);
        }

        let Some(superclass) = self.superclass_descriptor(descriptor) else {
            return Some(DexValue::Null);
        };

        Some(DexValue::Reference(std::rc::Rc::from(format!(
            "Ljava/lang/Class;:{superclass}"
        ))))
    }

    pub(super) fn class_get_interfaces(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let descriptor = class_reference_descriptor(invocation)?;

        let interfaces = self
            .class_interface_descriptors(descriptor)
            .into_iter()
            .map(|interface_descriptor| {
                DexValue::Reference(std::rc::Rc::from(format!(
                    "Ljava/lang/Class;:{interface_descriptor}"
                )))
            })
            .collect();

        Some(self.allocate_filled_array("[Ljava/lang/Class;".to_owned(), interfaces))
    }

    pub(super) fn class_get_declared_fields(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let descriptor = class_reference_descriptor(invocation)?;

        if let Some(loaded_class) = self.load_class(descriptor) {
            let mut fields = Vec::new();

            for encoded_field in loaded_class
                .class_def
                .static_fields
                .iter()
                .chain(loaded_class.class_def.instance_fields.iter())
            {
                let field = self
                    .field_id(loaded_class.dex_file_index, encoded_field.field_index)
                    .ok()?;
                fields.push(reflect_dex_field_value(&field, encoded_field.access_flags));
            }

            return Some(
                self.allocate_filled_array("[Ljava/lang/reflect/Field;".to_owned(), fields),
            );
        }

        Some(self.allocate_filled_array("[Ljava/lang/reflect/Field;".to_owned(), Vec::new()))
    }

    // cite: libcore Method.java#getParameterTypes
    pub(super) fn reflect_dex_method_value(&self, method: &DexMethodId) -> Option<DexValue> {
        let parameter_types = self.allocate_class_array(&method.proto.parameters)?;
        let parameter_key = map_identity_key(&parameter_types);

        Some(DexValue::Reference(std::rc::Rc::from(format!(
            "Ljava/lang/reflect/Method;:{}:{}:{parameter_key}",
            method.class_descriptor, method.name
        ))))
    }

    fn class_method_ids(&self, descriptor: &str) -> Vec<std::rc::Rc<DexMethodId>> {
        let Some(loaded_class) = self.load_class(descriptor) else {
            return Vec::new();
        };

        let mut methods = Vec::new();
        for encoded_method in loaded_class
            .class_def
            .direct_methods
            .iter()
            .chain(loaded_class.class_def.virtual_methods.iter())
        {
            let Ok(method) =
                self.method_id(loaded_class.dex_file_index, encoded_method.method_index)
            else {
                continue;
            };
            methods.push(method);
        }

        methods
    }

    // cite: art java_lang_Class.cc#Class_getDeclaredMethodsUnchecked
    pub(super) fn class_get_declared_methods(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexValue> {
        let descriptor = class_reference_descriptor(invocation)?;

        let methods = self
            .class_method_ids(descriptor)
            .iter()
            .filter_map(|method| self.reflect_dex_method_value(method))
            .collect();

        Some(self.allocate_filled_array("[Ljava/lang/reflect/Method;".to_owned(), methods))
    }

    // cite: libcore Class.java#getMethods
    pub(super) fn class_get_methods(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let descriptor = class_reference_descriptor(invocation)?;

        let mut methods = Vec::new();
        let mut signatures: Vec<(String, String)> = Vec::new();
        let mut visited: Vec<String> = Vec::new();
        let mut pending = vec![descriptor.to_owned()];
        while let Some(current) = pending.pop() {
            if visited.iter().any(|entry| entry == &current) {
                continue;
            }
            visited.push(current.clone());

            for method in self.class_method_ids(&current) {
                let signature = (method.name.clone(), method.proto.descriptor());
                if signatures.contains(&signature) {
                    continue;
                }
                signatures.push(signature);
                if let Some(value) = self.reflect_dex_method_value(&method) {
                    methods.push(value);
                }
            }

            pending.extend(self.class_interface_descriptors(&current));
            if let Some(superclass) = self.superclass_descriptor(&current) {
                pending.push(superclass);
            }
        }

        Some(self.allocate_filled_array("[Ljava/lang/reflect/Method;".to_owned(), methods))
    }

    pub(super) fn class_get_declared_field(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        if invocation.arguments[0] == DexValue::Null {
            return Some(DexExecutionResult::Value(DexValue::Null));
        }

        let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;
        // cite: art java_lang_Class.cc#Class_getDeclaredField, GetDeclaredField
        let field_name = match &invocation.arguments[1] {
            DexValue::Null | DexValue::Int(0) => {
                return Some(DexExecutionResult::Throw(
                    self.allocate_generated_exception(DexGeneratedException {
                        class_descriptor: "Ljava/lang/NullPointerException;".to_owned(),
                        detail_message: Some("name == null".to_owned()),
                    }),
                ));
            }
            DexValue::String(field_name) => field_name,
            _ => return None,
        };

        if let Some(loaded_class) = self.load_class(descriptor) {
            for encoded_field in loaded_class
                .class_def
                .static_fields
                .iter()
                .chain(loaded_class.class_def.instance_fields.iter())
            {
                let field = self
                    .field_id(loaded_class.dex_file_index, encoded_field.field_index)
                    .ok()?;
                if field.name == **field_name {
                    return Some(DexExecutionResult::Value(reflect_dex_field_value(
                        &field,
                        encoded_field.access_flags,
                    )));
                }
            }

            return Some(self.no_such_field_exception(descriptor, field_name));
        }

        if let Some(field) = reflect_bootstrap_field(descriptor, field_name) {
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from(format!(
                    "Ljava/lang/reflect/Field;:{}:{}",
                    field.class_descriptor, field.name
                )),
            )));
        }

        let declared_fields = bootstrap_declared_fields(descriptor)?;
        let Some(declared) = declared_fields
            .iter()
            .find(|declared| declared.name == &**field_name)
        else {
            return Some(self.no_such_field_exception(descriptor, field_name));
        };
        let field = DexFieldId {
            class_descriptor: descriptor.to_owned(),
            type_descriptor: declared.type_descriptor.to_owned(),
            name: declared.name.to_owned(),
        };

        Some(DexExecutionResult::Value(reflect_dex_field_value(
            &field,
            declared.access_flags,
        )))
    }

    fn no_such_field_exception(&self, descriptor: &str, field_name: &str) -> DexExecutionResult {
        // cite: art common_throws.cc#ThrowNoSuchFieldException
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: "Ljava/lang/NoSuchFieldException;".to_owned(),
            detail_message: Some(format!("No field {field_name} in class {descriptor}")),
        }))
    }

    pub(super) fn class_interface_descriptors(&self, descriptor: &str) -> Vec<String> {
        if let Some(proxy_class) = self.dynamic_proxy_class(descriptor) {
            return proxy_class.interfaces;
        }

        if let Some(cached) = self
            .caches
            .borrow()
            .interface_descriptors
            .get(descriptor)
            .cloned()
        {
            return cached;
        }

        let interfaces = if let Some(loaded_class) = self.load_class(descriptor) {
            loaded_class.class_def.interface_descriptors.clone()
        } else {
            bootstrap_direct_interface_descriptors(descriptor)
                .iter()
                .map(|interface_descriptor| (*interface_descriptor).to_owned())
                .collect()
        };

        self.caches
            .borrow_mut()
            .interface_descriptors
            .insert(descriptor.to_owned(), interfaces.clone());

        interfaces
    }

    pub(super) fn class_is_assignable_from(&self, invocation: &DexInvocation) -> Option<i32> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let target = class_reference_descriptor_from_value(&invocation.arguments[0])?;
        if invocation.arguments[1] == DexValue::Null {
            return Some(0);
        }

        let candidate = class_reference_descriptor_from_value(&invocation.arguments[1])?;
        Some(i32::from(self.descriptor_matches_type(candidate, target)))
    }

    pub(super) fn class_get_modifiers(&self, invocation: &DexInvocation) -> Option<i32> {
        let descriptor = class_reference_descriptor(invocation)?;

        if let Some(modifiers) = self.dynamic_proxy_class_modifiers(descriptor) {
            return i32::try_from(modifiers).ok();
        }

        let mut access_flags = self
            .load_class(descriptor)
            .map(|loaded_class| loaded_class.class_def.access_flags)
            .unwrap_or_else(|| bootstrap_class_modifiers(descriptor));
        if descriptor.contains('$') {
            access_flags |= DEX_ACC_STATIC;
        }

        i32::try_from(access_flags).ok()
    }

    // cite: libcore Class.java#getAnnotation
    pub(super) fn class_get_annotation(&self, invocation: &DexInvocation) -> Option<DexValue> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;
        let annotation_descriptor =
            class_reference_descriptor_from_value(&invocation.arguments[1])?;

        if let Some(annotation) =
            self.declared_runtime_annotation(descriptor, annotation_descriptor)
        {
            return self.annotation_instance(&annotation);
        }

        if !self.annotation_type_is_inherited(annotation_descriptor) {
            return Some(DexValue::Null);
        }

        let mut superclass = self
            .load_class(descriptor)
            .and_then(|loaded_class| loaded_class.class_def.superclass_descriptor.clone());
        while let Some(descriptor) = superclass {
            if let Some(annotation) =
                self.declared_runtime_annotation(&descriptor, annotation_descriptor)
            {
                return self.annotation_instance(&annotation);
            }
            superclass = self
                .load_class(&descriptor)
                .and_then(|loaded_class| loaded_class.class_def.superclass_descriptor.clone());
        }

        Some(DexValue::Null)
    }

    // cite: art dex_file_annotations.cc#GetAnnotationForClass
    fn declared_runtime_annotation(
        &self,
        descriptor: &str,
        annotation_descriptor: &str,
    ) -> Option<DexAnnotation> {
        let loaded_class = self.load_class(descriptor)?;
        let annotations = self.dex_files[loaded_class.dex_file_index]
            .class_annotations(&loaded_class.class_def)
            .ok()?;

        annotations.into_iter().find(|annotation| {
            annotation.visibility == DEX_VISIBILITY_RUNTIME
                && annotation.type_descriptor == annotation_descriptor
        })
    }

    // cite: libcore Class.java#getAnnotation
    fn annotation_type_is_inherited(&self, annotation_descriptor: &str) -> bool {
        self.declared_runtime_annotation(annotation_descriptor, "Ljava/lang/annotation/Inherited;")
            .is_some()
    }

    fn annotation_instance(&self, annotation: &DexAnnotation) -> Option<DexValue> {
        let object = self.allocate_object(annotation.type_descriptor.clone());
        let object_key = map_identity_key(&object);
        for element in &annotation.elements {
            let value = self.annotation_element_dex_value(&element.value)?;
            self.runtime
                .borrow_mut()
                .annotation_elements
                .insert((object_key.clone(), element.name.clone()), value);
        }

        Some(object)
    }

    fn annotation_element_dex_value(&self, value: &DexAnnotationValue) -> Option<DexValue> {
        match value {
            DexAnnotationValue::Int(value) => Some(DexValue::Int(*value)),
            DexAnnotationValue::Long(value) => Some(DexValue::Long(*value)),
            DexAnnotationValue::Float(value) => Some(DexValue::Float(*value)),
            DexAnnotationValue::Double(value) => Some(DexValue::Long(value.to_bits() as i64)),
            DexAnnotationValue::String(value) => {
                Some(DexValue::String(std::rc::Rc::from(value.clone())))
            }
            DexAnnotationValue::Type(descriptor) => Some(DexValue::Reference(std::rc::Rc::from(
                format!("Ljava/lang/Class;:{descriptor}"),
            ))),
            DexAnnotationValue::Boolean(value) => Some(DexValue::Int(i32::from(*value))),
            DexAnnotationValue::Null => Some(DexValue::Null),
            DexAnnotationValue::Array(values) => {
                let values = values
                    .iter()
                    .map(|value| self.annotation_element_dex_value(value))
                    .collect::<Option<Vec<DexValue>>>()?;

                Some(self.allocate_filled_array("[Ljava/lang/Object;".to_owned(), values))
            }
            DexAnnotationValue::Enum(_)
            | DexAnnotationValue::Annotation(_)
            | DexAnnotationValue::Unsupported { .. } => None,
        }
    }

    pub(super) fn annotation_element_value(
        &self,
        method: &DexMethodId,
        invocation: &DexInvocation,
    ) -> Option<DexValue> {
        if invocation.arguments.len() != 1 || !method.proto.parameters.is_empty() {
            return None;
        }

        let receiver_key = map_identity_key(&invocation.arguments[0]);
        self.runtime
            .borrow()
            .annotation_elements
            .get(&(receiver_key, method.name.clone()))
            .cloned()
    }

    pub(super) fn class_is_interface(&self, invocation: &DexInvocation) -> Option<i32> {
        let descriptor = class_reference_descriptor(invocation)?;

        let is_interface = self
            .load_class(descriptor)
            .map(|loaded_class| (loaded_class.class_def.access_flags & JAVA_ACC_INTERFACE) != 0)
            .unwrap_or_else(|| is_bootstrap_interface_descriptor(descriptor));

        Some(i32::from(is_interface))
    }

    pub(super) fn class_to_string(&self, invocation: &DexInvocation) -> Option<String> {
        let descriptor = class_reference_descriptor(invocation)?;

        self.class_to_string_descriptor(descriptor)
    }

    // cite: libcore Class.java#toString
    fn class_to_string_descriptor(&self, descriptor: &str) -> Option<String> {
        let name = class_display_name(descriptor)?;

        if is_primitive_descriptor(descriptor) {
            return Some(name);
        }

        let is_interface = self
            .load_class(descriptor)
            .map(|loaded_class| (loaded_class.class_def.access_flags & JAVA_ACC_INTERFACE) != 0)
            .unwrap_or_else(|| is_bootstrap_interface_descriptor(descriptor));
        if is_interface {
            return Some(format!("interface {name}"));
        }

        Some(format!("class {name}"))
    }

    pub(super) fn class_is_instance(&self, invocation: &DexInvocation) -> Option<i32> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let target = class_reference_descriptor_from_value(&invocation.arguments[0])?;
        Some(i32::from(
            self.value_matches_type(&invocation.arguments[1], target),
        ))
    }

    pub(super) fn class_cast(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let target = class_reference_descriptor_from_value(&invocation.arguments[0])?;
        let value = invocation.arguments[1].clone();
        // cite: libcore Class.java#cast, cannotCastMsg, getName
        if matches!(&value, DexValue::Null | DexValue::Int(0)) {
            return Some(DexExecutionResult::Value(DexValue::Null));
        }
        if !matches!(
            &value,
            DexValue::Object(_) | DexValue::Reference(_) | DexValue::String(_)
        ) {
            return None;
        }

        if self.value_matches_type(&value, target) {
            return Some(DexExecutionResult::Value(value));
        }

        let source_name = class_display_name(value_class_descriptor(&value)?)?;
        let target_name = class_display_name(target)?;
        let exception = self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: "Ljava/lang/ClassCastException;".to_owned(),
            detail_message: Some(format!("Cannot cast {source_name} to {target_name}")),
        });

        Some(DexExecutionResult::Throw(exception))
    }

    pub(super) fn reflect_method_invoke(&self, invocation: &DexInvocation) -> Option<DexValue> {
        if invocation.arguments.len() != 3 {
            return None;
        }

        let (class_descriptor, method_name) = reflect_method_reference(&invocation.arguments[0])?;
        if class_descriptor == "Landroid/os/Handler;" && method_name == "createAsync" {
            let arguments = self.reflect_method_argument_values(&invocation.arguments[2])?;
            if arguments.len() != 1 {
                return None;
            }
            let looper = match &arguments[0] {
                DexValue::Object(_) | DexValue::Reference(_) => arguments[0].clone(),
                DexValue::Uninitialized
                | DexValue::Null
                | DexValue::Int(_)
                | DexValue::Long(_)
                | DexValue::Float(_)
                | DexValue::String(_) => return None,
            };

            return Some(self.create_handler_for_looper(looper));
        }

        // cite: frameworks-base ActivityThread.java#currentActivityThread
        if class_descriptor == "Landroid/app/ActivityThread;"
            && method_name == "currentActivityThread"
        {
            return Some(DexValue::Reference(std::rc::Rc::from(
                "Landroid/app/ActivityThread;:main",
            )));
        }

        if class_descriptor == "Ljava/lang/Class;" && method_name == "isRecord" {
            let _target_class = class_reference_descriptor_from_value(&invocation.arguments[1])?;
            let arguments = self.reflect_method_argument_values(&invocation.arguments[2])?;
            if !arguments.is_empty() {
                return None;
            }

            return Some(DexValue::Reference(std::rc::Rc::from(
                "Ljava/lang/Boolean;:false",
            )));
        }

        reflect_method_invoke(invocation)?;
        Some(DexValue::Null)
    }

    pub(super) fn method_get_parameter_types(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexValue> {
        if invocation.arguments.len() != 1 {
            return None;
        }

        let parameter_key = reflect_method_parameter_key(&invocation.arguments[0])?;
        let descriptors = self.reflect_constructor_parameter_descriptors(parameter_key)?;

        self.allocate_class_array(&descriptors)
    }

    pub(super) fn reflect_method_get_return_type(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexValue> {
        if invocation.arguments.len() != 1 {
            return None;
        }

        let (class_descriptor, method_name) = reflect_method_reference(&invocation.arguments[0])?;
        let return_descriptor = self
            .reflect_method_return_descriptor(class_descriptor, method_name)
            .unwrap_or_else(|| "Ljava/lang/Object;".to_owned());

        Some(DexValue::Reference(std::rc::Rc::from(format!(
            "Ljava/lang/Class;:{return_descriptor}"
        ))))
    }

    pub(super) fn reflect_method_return_descriptor(
        &self,
        class_descriptor: &str,
        method_name: &str,
    ) -> Option<String> {
        self.reflect_method_return_descriptor_inner(class_descriptor, method_name, &mut Vec::new())
    }

    fn reflect_method_return_descriptor_inner(
        &self,
        class_descriptor: &str,
        method_name: &str,
        visited: &mut Vec<String>,
    ) -> Option<String> {
        if visited
            .iter()
            .any(|descriptor| descriptor == class_descriptor)
        {
            return None;
        }
        visited.push(class_descriptor.to_owned());

        if let Some(loaded_class) = self.load_class(class_descriptor) {
            for encoded_method in loaded_class
                .class_def
                .direct_methods
                .iter()
                .chain(loaded_class.class_def.virtual_methods.iter())
            {
                let Ok(method) =
                    self.method_id(loaded_class.dex_file_index, encoded_method.method_index)
                else {
                    continue;
                };
                if method.name == method_name {
                    return Some(method.proto.return_type.clone());
                }
            }
        }

        for interface_descriptor in self.class_interface_descriptors(class_descriptor) {
            if let Some(return_descriptor) = self.reflect_method_return_descriptor_inner(
                &interface_descriptor,
                method_name,
                visited,
            ) {
                return Some(return_descriptor);
            }
        }

        if let Some(superclass_descriptor) = self.superclass_descriptor(class_descriptor) {
            if let Some(return_descriptor) = self.reflect_method_return_descriptor_inner(
                &superclass_descriptor,
                method_name,
                visited,
            ) {
                return Some(return_descriptor);
            }
        }

        bootstrap_method_return_descriptor(class_descriptor, method_name).map(str::to_owned)
    }

    pub(super) fn reflect_method_argument_values(&self, value: &DexValue) -> Option<Vec<DexValue>> {
        match value {
            DexValue::Null | DexValue::Int(0) => Some(Vec::new()),
            DexValue::Object(_) | DexValue::Reference(_) => {
                let array_key = map_identity_key(value);
                self.runtime.borrow().array_entries.get(&array_key).cloned()
            }
            DexValue::Uninitialized
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => None,
        }
    }

    pub(super) fn reflect_constructor_new_instance(
        &self,
        invocation: &DexInvocation,
        depth: usize,
    ) -> Result<DexValue> {
        if invocation.arguments.len() != 2 {
            return Err(WinedroidError::new(format!(
                "Constructor.newInstance expected 2 arguments, got {}",
                invocation.arguments.len()
            )));
        }

        let (class_descriptor, parameter_key) =
            reflect_constructor_reference(&invocation.arguments[0]).ok_or_else(|| {
                WinedroidError::new(format!(
                    "Constructor.newInstance requires a constructor reference\nconstructor: {}",
                    invocation.arguments[0]
                ))
            })?;
        let parameters =
            self.reflect_constructor_parameter_descriptors(parameter_key)
                .ok_or_else(|| {
                    WinedroidError::new(format!(
                        "Constructor.newInstance could not resolve constructor parameter types\nconstructor: {}",
                        invocation.arguments[0]
                    ))
                })?;
        let arguments = self
            .reflect_method_argument_values(&invocation.arguments[1])
            .ok_or_else(|| {
                WinedroidError::new(format!(
                    "Constructor.newInstance requires an Object[] argument list\narguments: {}",
                    invocation.arguments[1]
                ))
            })?;
        if arguments.len() != parameters.len() {
            return Err(WinedroidError::new(format!(
                "Constructor.newInstance argument count does not match parameter count\nconstructor: {}\narguments: {}\nparameters: {}",
                invocation.arguments[0],
                arguments.len(),
                parameters.len()
            )));
        }

        let constructor_method = DexMethodId {
            class_descriptor: class_descriptor.to_owned(),
            name: "<init>".to_owned(),
            proto: crate::dex::DexProto {
                shorty: proto_shorty("V", &parameters).ok_or_else(|| {
                    WinedroidError::new(format!(
                        "Constructor.newInstance could not build constructor shorty\nconstructor: {}",
                        invocation.arguments[0]
                    ))
                })?,
                return_type: "V".to_owned(),
                parameters,
            },
        };
        let Some(resolved) = self.resolve_exact_method(&constructor_method)? else {
            return self.allocate_reflected_no_arg_object(class_descriptor, &constructor_method);
        };

        let object = self.allocate_object(class_descriptor.to_owned());
        let mut initial_arguments = Vec::with_capacity(arguments.len() + 1);
        initial_arguments.push(object.clone());
        initial_arguments.extend(arguments);

        let result = self.execute_method(None, &resolved, Some(&initial_arguments), depth + 1)?;
        match result {
            DexExecutionResult::Void => Ok(object),
            DexExecutionResult::Int(_)
            | DexExecutionResult::Value(_)
            | DexExecutionResult::Throw(_) => {
                Err(WinedroidError::new(format!(
                    "Constructor.newInstance target constructor did not complete normally\nconstructor: {}",
                    invocation.arguments[0]
                )))
            }
            DexExecutionResult::Parked(execution) => {
                self.discard_parked_execution(&execution);
                Err(WinedroidError::new(format!(
                    "Constructor.newInstance target constructor did not complete normally\nconstructor: {}",
                    invocation.arguments[0]
                )))
            }
        }
    }

    pub(super) fn allocate_reflected_no_arg_object(
        &self,
        class_descriptor: &str,
        constructor_method: &DexMethodId,
    ) -> Result<DexValue> {
        if !constructor_method.proto.parameters.is_empty() {
            return Err(WinedroidError::new(format!(
                "Constructor.newInstance target constructor was not found\nconstructor: {}.{}",
                constructor_method.class_descriptor,
                constructor_method.display_signature()
            )));
        }

        let class_exists = self.load_class(class_descriptor).is_some()
            || is_bootstrap_class_descriptor(class_descriptor);
        if !class_exists {
            return Err(WinedroidError::new(format!(
                "Constructor.newInstance target class was not found\nclass: {class_descriptor}"
            )));
        }

        Ok(self.allocate_object(class_descriptor.to_owned()))
    }

    // cite: libcore Class.java#getConstructors
    pub(super) fn class_get_constructors(&self, invocation: &DexInvocation) -> Option<DexValue> {
        if invocation.arguments.len() != 1 {
            return None;
        }

        if invocation.arguments[0] == DexValue::Null {
            return Some(DexValue::Null);
        }

        let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;
        let loaded = self.load_class(descriptor)?;

        let mut constructors = Vec::new();
        for encoded in &loaded.class_def.direct_methods {
            if encoded.access_flags & JAVA_ACC_PUBLIC == 0 {
                continue;
            }
            let method = self
                .method_id(loaded.dex_file_index, encoded.method_index)
                .ok()?;
            if method.name != "<init>" {
                continue;
            }

            let parameter_array = self.allocate_class_array(&method.proto.parameters)?;
            let parameter_key = map_identity_key(&parameter_array);
            constructors.push(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/reflect/Constructor;:{descriptor}:{parameter_key}"
            ))));
        }

        let array = self.allocate_array(
            "[Ljava/lang/reflect/Constructor;".to_owned(),
            i32::try_from(constructors.len()).ok()?,
        )?;
        self.runtime
            .borrow_mut()
            .array_entries
            .insert(map_identity_key(&array), constructors);

        Some(array)
    }

    // cite: libcore Constructor.java#getModifiers
    // cite: libcore Executable.java#getModifiersInternal, fixMethodFlags
    pub(super) fn constructor_get_modifiers(&self, invocation: &DexInvocation) -> Option<i32> {
        let [constructor] = invocation.arguments.as_slice() else {
            return None;
        };
        let (class_descriptor, parameter_key) = reflect_constructor_reference(constructor)?;
        let parameters = self.reflect_constructor_parameter_descriptors(parameter_key)?;
        let shorty = std::iter::once('V')
            .chain(
                parameters
                    .iter()
                    .map(|parameter| match parameter.as_bytes()[0] {
                        b'[' | b'L' => 'L',
                        other => char::from(other),
                    }),
            )
            .collect();
        let method = DexMethodId {
            class_descriptor: class_descriptor.to_owned(),
            name: "<init>".to_owned(),
            proto: crate::dex::DexProto {
                shorty,
                return_type: "V".to_owned(),
                parameters,
            },
        };
        let Some(resolved) = self.resolve_exact_method(&method).ok()? else {
            return (self.load_class(class_descriptor).is_none()
                && is_bootstrap_class_descriptor(class_descriptor))
            .then_some(JAVA_ACC_PUBLIC as i32);
        };
        let mut flags = resolved.encoded_method.access_flags;
        if flags & JAVA_ACC_ABSTRACT != 0 {
            flags &= !0x0100;
        }
        flags &= !0x0020;
        if flags & 0x0002_0000 != 0 {
            flags |= 0x0020;
        }

        i32::try_from(flags & 0xffff).ok()
    }

    // cite: libcore Constructor.java#getParameterTypes
    pub(super) fn constructor_get_parameter_types(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexValue> {
        if invocation.arguments.len() != 1 {
            return None;
        }

        let (_, parameter_key) = reflect_constructor_reference(&invocation.arguments[0])?;
        let descriptors = self.reflect_constructor_parameter_descriptors(parameter_key)?;

        self.allocate_class_array(&descriptors)
    }

    pub(super) fn allocate_class_array(&self, descriptors: &[String]) -> Option<DexValue> {
        let classes: Vec<DexValue> = descriptors
            .iter()
            .map(|descriptor| {
                DexValue::Reference(std::rc::Rc::from(format!("Ljava/lang/Class;:{descriptor}")))
            })
            .collect();
        let array = self.allocate_array(
            "[Ljava/lang/Class;".to_owned(),
            i32::try_from(classes.len()).ok()?,
        )?;
        self.runtime
            .borrow_mut()
            .array_entries
            .insert(map_identity_key(&array), classes);

        Some(array)
    }

    pub(super) fn reflect_constructor_parameter_descriptors(
        &self,
        parameter_key: &str,
    ) -> Option<Vec<String>> {
        if matches!(parameter_key, "int:0" | "null") {
            return Some(Vec::new());
        }

        let parameters = self
            .runtime
            .borrow()
            .array_entries
            .get(parameter_key)?
            .clone();
        let mut descriptors = Vec::with_capacity(parameters.len());

        for parameter in parameters {
            descriptors.push(class_reference_descriptor_from_value(&parameter)?.to_owned());
        }

        Some(descriptors)
    }

    pub(super) fn value_matches_type(&self, value: &DexValue, target_descriptor: &str) -> bool {
        match value {
            DexValue::Object(object) => {
                self.descriptor_matches_type(&object.class_descriptor, target_descriptor)
            }
            DexValue::Reference(reference) => {
                let Some(descriptor) = reference_descriptor(reference) else {
                    return reference.as_ref() == target_descriptor;
                };

                self.descriptor_matches_type(descriptor, target_descriptor)
            }
            DexValue::String(_) => {
                self.descriptor_matches_type("Ljava/lang/String;", target_descriptor)
            }
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_) => false,
        }
    }

    pub(super) fn descriptor_matches_type(&self, candidate: &str, target: &str) -> bool {
        // cite: libcore Class.java#isAssignableFrom
        if candidate == target {
            return true;
        }

        if target == "Ljava/lang/Object;"
            && (candidate.starts_with('L') || candidate.starts_with('['))
        {
            return true;
        }

        if candidate.starts_with('[') && target.starts_with('[') {
            return self.descriptor_matches_type(&candidate[1..], &target[1..]);
        }

        self.descriptor_matches_type_inner(candidate, target, &mut Vec::new())
    }

    pub(super) fn descriptor_matches_type_inner(
        &self,
        candidate: &str,
        target: &str,
        visited: &mut Vec<String>,
    ) -> bool {
        if visited.iter().any(|descriptor| descriptor == candidate) {
            return false;
        }
        visited.push(candidate.to_owned());

        if let Some(proxy_class) = self.dynamic_proxy_class(candidate) {
            if target == "Ljava/lang/reflect/Proxy;" {
                return true;
            }
            for interface_descriptor in &proxy_class.interfaces {
                if interface_descriptor == target
                    || self.descriptor_matches_type_inner(interface_descriptor, target, visited)
                {
                    return true;
                }
            }
            return false;
        }

        let Some(loaded_class) = self.load_class(candidate) else {
            return self.bootstrap_descriptor_matches_type(candidate, target, visited);
        };

        for interface_descriptor in &loaded_class.class_def.interface_descriptors {
            if interface_descriptor == target
                || self.descriptor_matches_type_inner(interface_descriptor, target, visited)
            {
                return true;
            }
        }

        let Some(superclass_descriptor) = &loaded_class.class_def.superclass_descriptor else {
            return self.bootstrap_descriptor_matches_type(candidate, target, visited);
        };

        if superclass_descriptor == target
            || self.descriptor_matches_type_inner(superclass_descriptor, target, visited)
        {
            return true;
        }

        self.bootstrap_descriptor_matches_type(candidate, target, visited)
    }

    pub(super) fn bootstrap_descriptor_matches_type(
        &self,
        candidate: &str,
        target: &str,
        visited: &mut Vec<String>,
    ) -> bool {
        for interface_descriptor in bootstrap_direct_interface_descriptors(candidate) {
            if *interface_descriptor == target
                || self.descriptor_matches_type_inner(interface_descriptor, target, visited)
            {
                return true;
            }
        }

        let Some(superclass_descriptor) = bootstrap_superclass_descriptor(candidate) else {
            return false;
        };

        superclass_descriptor == target
            || self.descriptor_matches_type_inner(superclass_descriptor, target, visited)
    }
}

pub(super) fn class_get_name(invocation: &DexInvocation) -> Option<String> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let descriptor = class_reference_descriptor(invocation)?;

    // cite: art class.cc#ComputeName
    // cite: art descriptors_names.cc#DescriptorToDot
    class_display_name(descriptor)
}

fn class_display_name(descriptor: &str) -> Option<String> {
    primitive_descriptor_to_java_name(descriptor)
        .map(str::to_owned)
        .or_else(|| descriptor_to_java_name(descriptor))
}

// cite: art descriptors_names.cc#IsValidBinaryClassName, DotToDescriptor
fn class_for_name_descriptor(class_name: &str) -> Option<String> {
    let mut name = class_name;
    let mut array_dimensions = 0usize;
    while let Some(component) = name.strip_prefix('[') {
        array_dimensions += 1;
        if array_dimensions > 255 {
            return None;
        }
        name = component;
    }

    if array_dimensions != 0 {
        let valid_component = match name {
            "B" | "C" | "D" | "F" | "I" | "J" | "S" | "Z" => true,
            _ => name
                .strip_prefix('L')
                .and_then(|name| name.strip_suffix(';'))
                .is_some_and(valid_binary_class_components),
        };
        if !valid_component {
            return None;
        }
    } else if !valid_binary_class_components(name) {
        return None;
    }

    let descriptor = class_name.replace('.', "/");
    if array_dimensions == 0 {
        Some(format!("L{descriptor};"))
    } else {
        Some(descriptor)
    }
}

fn valid_binary_class_components(name: &str) -> bool {
    !name.is_empty()
        && name
            .split('.')
            .all(|component| !component.is_empty() && component.chars().all(valid_dex_name_char))
}

fn valid_dex_name_char(character: char) -> bool {
    if character.is_ascii() {
        return character == ' '
            || character == '$'
            || character == '-'
            || character == '_'
            || character.is_ascii_alphanumeric();
    }

    let code = character as u32;
    !(0x80..=0x9f).contains(&code)
        && !(0x200b..=0x200f).contains(&code)
        && !(0x2028..=0x202e).contains(&code)
        && !(0xfff0..=0xffff).contains(&code)
}

fn class_new_instance_pretty_class(descriptor: &str) -> Result<String> {
    let name = descriptor_to_pretty_name(descriptor).ok_or_else(|| {
        WinedroidError::new(format!(
            "Class.newInstance target descriptor is invalid\ndescriptor: {descriptor}"
        ))
    })?;

    // cite: art class.cc#Class::PrettyClass
    Ok(format!("java.lang.Class<{name}>"))
}

fn primitive_descriptor_to_java_name(descriptor: &str) -> Option<&'static str> {
    match descriptor {
        "Z" => Some("boolean"),
        "B" => Some("byte"),
        "C" => Some("char"),
        "S" => Some("short"),
        "I" => Some("int"),
        "J" => Some("long"),
        "F" => Some("float"),
        "D" => Some("double"),
        "V" => Some("void"),
        _ => None,
    }
}

pub(super) fn class_get_simple_name(invocation: &DexInvocation) -> Option<String> {
    let name = class_get_name(invocation)?;
    let simple_start = name.rfind(['.', '$']).map(|index| index + 1).unwrap_or(0);

    Some(name[simple_start..].to_owned())
}

pub(super) fn class_is_array(invocation: &DexInvocation) -> Option<i32> {
    let descriptor = class_reference_descriptor(invocation)?;

    Some(i32::from(descriptor.starts_with('[')))
}

pub(super) fn class_is_member_class(invocation: &DexInvocation) -> Option<i32> {
    let descriptor = class_reference_descriptor(invocation)?;

    Some(i32::from(descriptor.contains('$')))
}

pub(super) fn class_is_primitive(invocation: &DexInvocation) -> Option<i32> {
    let descriptor = class_reference_descriptor(invocation)?;

    Some(i32::from(matches!(
        descriptor,
        "Z" | "B" | "C" | "S" | "I" | "J" | "F" | "D" | "V"
    )))
}

pub(super) fn class_get_component_type(invocation: &DexInvocation) -> Option<DexValue> {
    let descriptor = class_reference_descriptor(invocation)?;
    let Some(component_descriptor) = array_component_descriptor(descriptor) else {
        return Some(DexValue::Null);
    };

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/Class;:{component_descriptor}"
    ))))
}

pub(super) fn array_component_descriptor(descriptor: &str) -> Option<&str> {
    descriptor.strip_prefix('[')
}

pub(super) fn class_get_package(invocation: &DexInvocation) -> Option<DexValue> {
    let descriptor = class_reference_descriptor(invocation)?;
    let package_name = descriptor_package_name(descriptor)?;

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/Package;:{package_name}"
    ))))
}

pub(super) fn class_get_declared_constructor(invocation: &DexInvocation) -> Option<DexValue> {
    if invocation.arguments.len() != 2 {
        return None;
    }

    if invocation.arguments[0] == DexValue::Null {
        return Some(DexValue::Null);
    }

    let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;
    let parameter_key = map_identity_key(&invocation.arguments[1]);

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/reflect/Constructor;:{descriptor}:{parameter_key}"
    ))))
}

pub(super) fn class_get_method(invocation: &DexInvocation, method_name: &str) -> Option<DexValue> {
    if invocation.arguments.len() != 3 {
        return None;
    }

    if invocation.arguments[0] == DexValue::Null {
        return Some(DexValue::Null);
    }

    let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;
    let parameter_key = map_identity_key(&invocation.arguments[2]);

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/reflect/Method;:{descriptor}:{method_name}:{parameter_key}"
    ))))
}

pub(super) fn reflect_method_reference(value: &DexValue) -> Option<(&str, &str)> {
    let DexValue::Reference(reference) = value else {
        return None;
    };
    let method_reference = reference.strip_prefix("Ljava/lang/reflect/Method;:")?;
    let (class_descriptor, rest) = method_reference.split_once(':')?;
    let (method_name, _parameter_key) = rest.split_once(':')?;

    Some((class_descriptor, method_name))
}

fn reflect_method_parameter_key(value: &DexValue) -> Option<&str> {
    let DexValue::Reference(reference) = value else {
        return None;
    };
    let method_reference = reference.strip_prefix("Ljava/lang/reflect/Method;:")?;
    let (_, rest) = method_reference.split_once(':')?;
    let (_, parameter_key) = rest.split_once(':')?;

    Some(parameter_key)
}

pub(super) fn reflect_method_get_name(invocation: &DexInvocation) -> Option<String> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let (_, method_name) = reflect_method_reference(&invocation.arguments[0])?;

    Some(method_name.to_owned())
}

pub(super) fn reflect_method_get_declaring_class(invocation: &DexInvocation) -> Option<DexValue> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let (class_descriptor, _) = reflect_method_reference(&invocation.arguments[0])?;

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/Class;:{class_descriptor}"
    ))))
}

pub(super) fn reflect_constructor_reference(value: &DexValue) -> Option<(&str, &str)> {
    let DexValue::Reference(reference) = value else {
        return None;
    };
    let constructor_reference = reference.strip_prefix("Ljava/lang/reflect/Constructor;:")?;

    constructor_reference.split_once(':')
}

pub(super) fn class_get_field(invocation: &DexInvocation) -> Option<DexValue> {
    if invocation.arguments.len() != 2 {
        return None;
    }

    if invocation.arguments[0] == DexValue::Null {
        return Some(DexValue::Null);
    }

    let descriptor = class_reference_descriptor_from_value(&invocation.arguments[0])?;
    let DexValue::String(field_name) = &invocation.arguments[1] else {
        return None;
    };
    let field = reflect_bootstrap_field(descriptor, field_name)?;

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/reflect/Field;:{}:{}",
        field.class_descriptor, field.name
    ))))
}

pub(super) fn reflect_dex_field_value(field: &DexFieldId, access_flags: u32) -> DexValue {
    DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/reflect/Field;:{}:{}:{}:{}",
        field.class_descriptor, field.name, field.type_descriptor, access_flags
    )))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ReflectFieldReference {
    field: DexFieldId,
    access_flags: Option<u32>,
}

impl DexProgram {
    pub(super) fn reflect_field_get_int(&self, invocation: &DexInvocation) -> Option<i32> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let field = reflect_field_reference(&invocation.arguments[0])?;
        let value = self.reflect_field_read_value(&field, &invocation.arguments[1])?;

        match value {
            DexValue::Int(value) => Some(value),
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_)
            | DexValue::Object(_)
            | DexValue::Reference(_) => None,
        }
    }

    pub(super) fn reflect_field_get(&self, invocation: &DexInvocation) -> Option<DexValue> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        let field = reflect_field_reference(&invocation.arguments[0])?;
        let value = self.reflect_field_read_value(&field, &invocation.arguments[1])?;

        box_reflected_field_value(&field.field, value)
    }

    pub(super) fn reflect_field_set(&self, invocation: &DexInvocation) -> Option<()> {
        if invocation.arguments.len() != 3 {
            return None;
        }

        let field = reflect_field_reference(&invocation.arguments[0])?;
        let value = invocation.arguments[2].clone();
        let Some(access_flags) = field.access_flags else {
            return None;
        };

        if access_flags & DEX_ACC_STATIC != 0 {
            self.write_stored_static_field(&field.field, value);
            return Some(());
        }

        match &invocation.arguments[1] {
            DexValue::Object(_) | DexValue::Reference(_) => {}
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        }

        self.write_stored_instance_field(&invocation.arguments[1], &field.field, value);

        Some(())
    }

    pub(super) fn reflect_field_read_value(
        &self,
        field: &ReflectFieldReference,
        object: &DexValue,
    ) -> Option<DexValue> {
        let Some(access_flags) = field.access_flags else {
            return bootstrap_static_field(&field.field);
        };

        if access_flags & DEX_ACC_STATIC != 0 {
            return self
                .read_stored_static_field(&field.field)
                .or_else(|| bootstrap_static_field(&field.field))
                .or_else(|| default_field_value(&field.field));
        }

        match object {
            DexValue::Object(_) | DexValue::Reference(_) => {}
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        }

        self.read_stored_instance_field(object, &field.field)
            .or_else(|| self.read_bootstrap_instance_field(object, &field.field))
            .or_else(|| default_field_value(&field.field))
    }

    pub(super) fn unsafe_object_field_offset(&self, invocation: &DexInvocation) -> Option<i64> {
        if invocation.arguments.len() != 2 {
            return None;
        }

        match &invocation.arguments[0] {
            DexValue::Object(_) | DexValue::Reference(_) => {}
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        }

        let field = reflect_field_reference(&invocation.arguments[1])?.field;
        let offset = i64::from(stable_hash_i32(&field.display_signature()));

        self.runtime
            .borrow_mut()
            .unsafe_field_offsets
            .insert(offset, field);

        Some(offset)
    }

    pub(super) fn unsafe_compare_and_swap_object(&self, invocation: &DexInvocation) -> Option<i32> {
        if invocation.arguments.len() != 6 {
            return None;
        }

        match &invocation.arguments[0] {
            DexValue::Object(_) | DexValue::Reference(_) => {}
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        }

        let target = &invocation.arguments[1];
        let DexValue::Long(offset) = invocation.arguments[2] else {
            return None;
        };
        let DexValue::Long(high_slot_offset) = invocation.arguments[3] else {
            return None;
        };
        if offset != high_slot_offset {
            return None;
        }

        let field = self
            .runtime
            .borrow()
            .unsafe_field_offsets
            .get(&offset)?
            .clone();
        if !field.type_descriptor.starts_with('L') && !field.type_descriptor.starts_with('[') {
            return None;
        }

        let expected = atomic_reference_value(&invocation.arguments[4])?;
        let next = atomic_reference_value(&invocation.arguments[5])?;
        let current = self
            .read_stored_instance_field(target, &field)
            .or_else(|| self.read_bootstrap_instance_field(target, &field))
            .or_else(|| default_field_value(&field))?;

        if current != expected {
            return Some(0);
        }

        self.write_stored_instance_field(target, &field, next)
            .then_some(1)
    }

    pub(super) fn unsafe_put_object_volatile(&self, invocation: &DexInvocation) -> Option<()> {
        if invocation.arguments.len() != 5 {
            return None;
        }

        match &invocation.arguments[0] {
            DexValue::Object(_) | DexValue::Reference(_) => {}
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        }

        let target = &invocation.arguments[1];
        let DexValue::Long(offset) = invocation.arguments[2] else {
            return None;
        };
        let DexValue::Long(high_slot_offset) = invocation.arguments[3] else {
            return None;
        };
        if offset != high_slot_offset {
            return None;
        }

        let field = self
            .runtime
            .borrow()
            .unsafe_field_offsets
            .get(&offset)?
            .clone();
        if !field.type_descriptor.starts_with('L') && !field.type_descriptor.starts_with('[') {
            return None;
        }

        let value = atomic_reference_value(&invocation.arguments[4])?;

        self.write_stored_instance_field(target, &field, value)
            .then_some(())
    }

    pub(super) fn unsafe_get_object_volatile(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexValue> {
        if invocation.arguments.len() != 4 {
            return None;
        }

        match &invocation.arguments[0] {
            DexValue::Object(_) | DexValue::Reference(_) => {}
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        }

        let target = &invocation.arguments[1];
        let DexValue::Long(offset) = invocation.arguments[2] else {
            return None;
        };
        let DexValue::Long(high_slot_offset) = invocation.arguments[3] else {
            return None;
        };
        if offset != high_slot_offset {
            return None;
        }

        let field = self
            .runtime
            .borrow()
            .unsafe_field_offsets
            .get(&offset)?
            .clone();
        if !field.type_descriptor.starts_with('L') && !field.type_descriptor.starts_with('[') {
            return None;
        }

        self.read_stored_instance_field(target, &field)
            .or_else(|| self.read_bootstrap_instance_field(target, &field))
            .or_else(|| default_field_value(&field))
    }

    pub(super) fn unsafe_get_and_set_object(&self, invocation: &DexInvocation) -> Option<DexValue> {
        // cite: libcore Unsafe.java#getAndSetObject, getObjectVolatile, compareAndSwapObject
        if invocation.arguments.len() != 5 {
            return None;
        }

        match &invocation.arguments[0] {
            DexValue::Object(_) | DexValue::Reference(_) => {}
            DexValue::Uninitialized
            | DexValue::Null
            | DexValue::Int(_)
            | DexValue::Long(_)
            | DexValue::Float(_)
            | DexValue::String(_) => return None,
        }

        let target = &invocation.arguments[1];
        let DexValue::Long(offset) = invocation.arguments[2] else {
            return None;
        };
        let DexValue::Long(high_slot_offset) = invocation.arguments[3] else {
            return None;
        };
        if offset != high_slot_offset {
            return None;
        }

        let field = self
            .runtime
            .borrow()
            .unsafe_field_offsets
            .get(&offset)?
            .clone();
        if !field.type_descriptor.starts_with('L') && !field.type_descriptor.starts_with('[') {
            return None;
        }

        let next = atomic_reference_value(&invocation.arguments[4])?;
        let current = self
            .read_stored_instance_field(target, &field)
            .or_else(|| self.read_bootstrap_instance_field(target, &field))
            .or_else(|| default_field_value(&field))?;
        self.write_stored_instance_field(target, &field, next)
            .then_some(current)
    }
}

pub(super) fn box_reflected_field_value(field: &DexFieldId, value: DexValue) -> Option<DexValue> {
    box_primitive_value(&field.type_descriptor, value)
}

pub(super) fn box_primitive_value(type_descriptor: &str, value: DexValue) -> Option<DexValue> {
    match type_descriptor {
        "Z" => match value {
            DexValue::Int(0) => Some(DexValue::Reference(std::rc::Rc::from(
                "Ljava/lang/Boolean;:false",
            ))),
            DexValue::Int(_) => Some(DexValue::Reference(std::rc::Rc::from(
                "Ljava/lang/Boolean;:true",
            ))),
            _ => None,
        },
        "B" => match value {
            DexValue::Int(value) => Some(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/Byte;:{value}"
            )))),
            _ => None,
        },
        "C" => match value {
            DexValue::Int(value) => Some(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/Character;:{value}"
            )))),
            _ => None,
        },
        "S" => match value {
            DexValue::Int(value) => Some(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/Short;:{value}"
            )))),
            _ => None,
        },
        "I" => match value {
            DexValue::Int(value) => Some(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/Integer;:{value}"
            )))),
            _ => None,
        },
        "J" => match value {
            DexValue::Long(value) => Some(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/Long;:{value}"
            )))),
            _ => None,
        },
        "D" => match value {
            DexValue::Long(bits) => {
                let bits = bits as u64;
                Some(DexValue::Reference(std::rc::Rc::from(format!(
                    "Ljava/lang/Double;:{bits:016x}"
                ))))
            }
            _ => None,
        },
        "F" => match value {
            DexValue::Float(value) => Some(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/Float;:{:08x}",
                value.to_bits()
            )))),
            DexValue::Int(value) => Some(DexValue::Reference(std::rc::Rc::from(format!(
                "Ljava/lang/Float;:{:08x}",
                value
            )))),
            _ => None,
        },
        _ => match value {
            DexValue::String(_) | DexValue::Object(_) | DexValue::Reference(_) | DexValue::Null => {
                Some(value)
            }
            DexValue::Int(0) => Some(DexValue::Null),
            DexValue::Uninitialized | DexValue::Int(_) | DexValue::Long(_) | DexValue::Float(_) => {
                None
            }
        },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReflectArrayPrimitive {
    Boolean,
    Byte,
    Char,
    Short,
    Int,
    Long,
    Float,
    Double,
}

impl ReflectArrayPrimitive {
    // cite: libcore Array.java#getBoolean, getByte, getChar, getShort, getInt, getLong, getFloat, getDouble
    fn reads_component(self, component: &str) -> bool {
        match self {
            Self::Boolean => component == "Z",
            Self::Byte => component == "B",
            Self::Char => component == "C",
            Self::Short => matches!(component, "S" | "B"),
            Self::Int => matches!(component, "I" | "B" | "C" | "S"),
            Self::Long => matches!(component, "J" | "B" | "C" | "I" | "S"),
            Self::Float => matches!(component, "F" | "B" | "C" | "I" | "J" | "S"),
            Self::Double => matches!(component, "D" | "B" | "C" | "F" | "I" | "J" | "S"),
        }
    }

    // cite: libcore Array.java#setBoolean, setByte, setChar, setShort, setInt, setLong, setFloat, setDouble
    fn writes_component(self, component: &str) -> bool {
        match self {
            Self::Boolean => component == "Z",
            Self::Byte => matches!(component, "B" | "D" | "F" | "I" | "J" | "S"),
            Self::Char => matches!(component, "C" | "D" | "F" | "I" | "J"),
            Self::Short => matches!(component, "S" | "D" | "F" | "I" | "J"),
            Self::Int => matches!(component, "I" | "D" | "F" | "J"),
            Self::Long => matches!(component, "J" | "D" | "F"),
            Self::Float => matches!(component, "F" | "D"),
            Self::Double => component == "D",
        }
    }

    fn result(self, number: ReflectArrayNumber) -> DexExecutionResult {
        match self {
            Self::Boolean | Self::Byte | Self::Char | Self::Short | Self::Int => {
                DexExecutionResult::Int(number.as_i32())
            }
            Self::Long => DexExecutionResult::Value(DexValue::Long(number.as_i64())),
            Self::Float => DexExecutionResult::Value(DexValue::Float(number.as_f32())),
            Self::Double => {
                DexExecutionResult::Value(DexValue::Long(number.as_f64().to_bits() as i64))
            }
        }
    }

    fn number(self, value: &DexValue) -> Option<ReflectArrayNumber> {
        match self {
            Self::Boolean => match value {
                DexValue::Int(value) => Some(ReflectArrayNumber::Int(i32::from(*value != 0))),
                _ => None,
            },
            Self::Byte => match value {
                DexValue::Int(value) => Some(ReflectArrayNumber::Int(i32::from(*value as i8))),
                _ => None,
            },
            Self::Char => match value {
                DexValue::Int(value) => Some(ReflectArrayNumber::Int(i32::from(*value as u16))),
                _ => None,
            },
            Self::Short => match value {
                DexValue::Int(value) => Some(ReflectArrayNumber::Int(i32::from(*value as i16))),
                _ => None,
            },
            Self::Int => match value {
                DexValue::Int(value) => Some(ReflectArrayNumber::Int(*value)),
                _ => None,
            },
            Self::Long => match value {
                DexValue::Long(value) => Some(ReflectArrayNumber::Long(*value)),
                _ => None,
            },
            Self::Float => match value {
                DexValue::Float(value) => Some(ReflectArrayNumber::Float(*value)),
                DexValue::Int(bits) => {
                    Some(ReflectArrayNumber::Float(f32::from_bits(*bits as u32)))
                }
                _ => None,
            },
            Self::Double => match value {
                DexValue::Long(bits) => {
                    Some(ReflectArrayNumber::Double(f64::from_bits(*bits as u64)))
                }
                _ => None,
            },
        }
    }
}

#[derive(Clone, Copy)]
enum ReflectArrayNumber {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
}

impl ReflectArrayNumber {
    fn as_i32(self) -> i32 {
        match self {
            Self::Int(value) => value,
            Self::Long(value) => value as i32,
            Self::Float(value) => value as i32,
            Self::Double(value) => value as i32,
        }
    }

    fn as_i64(self) -> i64 {
        match self {
            Self::Int(value) => i64::from(value),
            Self::Long(value) => value,
            Self::Float(value) => value as i64,
            Self::Double(value) => value as i64,
        }
    }

    fn as_f32(self) -> f32 {
        match self {
            Self::Int(value) => value as f32,
            Self::Long(value) => value as f32,
            Self::Float(value) => value,
            Self::Double(value) => value as f32,
        }
    }

    fn as_f64(self) -> f64 {
        match self {
            Self::Int(value) => f64::from(value),
            Self::Long(value) => value as f64,
            Self::Float(value) => f64::from(value),
            Self::Double(value) => value,
        }
    }
}

fn reflect_array_primitive_for_component(component: &str) -> Option<ReflectArrayPrimitive> {
    match component {
        "Z" => Some(ReflectArrayPrimitive::Boolean),
        "B" => Some(ReflectArrayPrimitive::Byte),
        "C" => Some(ReflectArrayPrimitive::Char),
        "S" => Some(ReflectArrayPrimitive::Short),
        "I" => Some(ReflectArrayPrimitive::Int),
        "J" => Some(ReflectArrayPrimitive::Long),
        "F" => Some(ReflectArrayPrimitive::Float),
        "D" => Some(ReflectArrayPrimitive::Double),
        _ => None,
    }
}

fn reflect_array_number(component: &str, value: &DexValue) -> Option<ReflectArrayNumber> {
    reflect_array_primitive_for_component(component)?.number(value)
}

fn reflect_array_stored_value(component: &str, number: ReflectArrayNumber) -> Option<DexValue> {
    match component {
        "Z" => Some(DexValue::Int(i32::from(number.as_i32() != 0))),
        "B" => Some(DexValue::Int(i32::from(number.as_i32() as i8))),
        "C" => Some(DexValue::Int(i32::from(number.as_i32() as u16))),
        "S" => Some(DexValue::Int(i32::from(number.as_i32() as i16))),
        "I" => Some(DexValue::Int(number.as_i32())),
        "J" => Some(DexValue::Long(number.as_i64())),
        "F" => Some(DexValue::Int(number.as_f32().to_bits() as i32)),
        "D" => Some(DexValue::Long(number.as_f64().to_bits() as i64)),
        _ => None,
    }
}

fn reflect_array_boxed_number(
    value: &DexValue,
) -> Option<(ReflectArrayPrimitive, ReflectArrayNumber)> {
    let DexValue::Reference(reference) = value else {
        return None;
    };
    if reference.as_ref() == "Ljava/lang/Boolean;:true" {
        return Some((ReflectArrayPrimitive::Boolean, ReflectArrayNumber::Int(1)));
    }
    if reference.as_ref() == "Ljava/lang/Boolean;:false" {
        return Some((ReflectArrayPrimitive::Boolean, ReflectArrayNumber::Int(0)));
    }
    if let Some(payload) = reference.strip_prefix("Ljava/lang/Byte;:") {
        return Some((
            ReflectArrayPrimitive::Byte,
            ReflectArrayNumber::Int(payload.parse().ok()?),
        ));
    }
    if let Some(payload) = reference.strip_prefix("Ljava/lang/Character;:") {
        return Some((
            ReflectArrayPrimitive::Char,
            ReflectArrayNumber::Int(payload.parse().ok()?),
        ));
    }
    if let Some(payload) = reference.strip_prefix("Ljava/lang/Short;:") {
        return Some((
            ReflectArrayPrimitive::Short,
            ReflectArrayNumber::Int(payload.parse().ok()?),
        ));
    }
    if let Some(payload) = reference.strip_prefix("Ljava/lang/Integer;:") {
        return Some((
            ReflectArrayPrimitive::Int,
            ReflectArrayNumber::Int(payload.parse().ok()?),
        ));
    }
    if let Some(payload) = reference.strip_prefix("Ljava/lang/Long;:") {
        return Some((
            ReflectArrayPrimitive::Long,
            ReflectArrayNumber::Long(payload.parse().ok()?),
        ));
    }
    if let Some(payload) = reference.strip_prefix("Ljava/lang/Float;:") {
        let bits = u32::from_str_radix(payload, 16).ok()?;

        return Some((
            ReflectArrayPrimitive::Float,
            ReflectArrayNumber::Float(f32::from_bits(bits)),
        ));
    }
    if let Some(payload) = reference.strip_prefix("Ljava/lang/Double;:") {
        let bits = u64::from_str_radix(payload, 16).ok()?;

        return Some((
            ReflectArrayPrimitive::Double,
            ReflectArrayNumber::Double(f64::from_bits(bits)),
        ));
    }

    None
}

pub(super) fn reflect_field_get_name(invocation: &DexInvocation) -> Option<String> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    Some(
        reflect_field_reference(&invocation.arguments[0])?
            .field
            .name,
    )
}

pub(super) fn reflect_field_get_type(invocation: &DexInvocation) -> Option<DexValue> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let field = reflect_field_reference(&invocation.arguments[0])?.field;

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/Class;:{}",
        field.type_descriptor
    ))))
}

pub(super) fn reflect_field_get_modifiers(invocation: &DexInvocation) -> Option<i32> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let field = reflect_field_reference(&invocation.arguments[0])?;
    let access_flags = field
        .access_flags
        .unwrap_or(JAVA_ACC_PUBLIC | DEX_ACC_STATIC | JAVA_ACC_FINAL);

    i32::try_from(access_flags).ok()
}

pub(super) fn reflect_field_is_synthetic(invocation: &DexInvocation) -> Option<i32> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let field = reflect_field_reference(&invocation.arguments[0])?;
    let access_flags = field.access_flags.unwrap_or(0);

    Some(i32::from(access_flags & JAVA_ACC_SYNTHETIC != 0))
}

pub(super) fn reflect_field_equals(invocation: &DexInvocation) -> Option<i32> {
    if invocation.arguments.len() != 2 {
        return None;
    }

    Some(i32::from(
        invocation.arguments[0] == invocation.arguments[1],
    ))
}

pub(super) fn reflect_field_hash_code(invocation: &DexInvocation) -> Option<i32> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let DexValue::Reference(reference) = &invocation.arguments[0] else {
        return None;
    };

    Some(stable_hash_i32(reference))
}

pub(super) fn reflect_field_reference(value: &DexValue) -> Option<ReflectFieldReference> {
    let DexValue::Reference(reference) = value else {
        return None;
    };
    let field_reference = reference.strip_prefix("Ljava/lang/reflect/Field;:")?;
    if let Some((field_prefix, access_flags)) = field_reference.rsplit_once(':') {
        if let Ok(access_flags) = access_flags.parse::<u32>() {
            let (field_prefix, type_descriptor) = field_prefix.rsplit_once(':')?;
            let (class_descriptor, field_name) = field_prefix.rsplit_once(':')?;

            return Some(ReflectFieldReference {
                field: DexFieldId {
                    class_descriptor: class_descriptor.to_owned(),
                    type_descriptor: type_descriptor.to_owned(),
                    name: field_name.to_owned(),
                },
                access_flags: Some(access_flags),
            });
        }
    }

    let (class_descriptor, field_name) = field_reference.rsplit_once(':')?;
    let field = reflect_bootstrap_field(class_descriptor, field_name)?;

    Some(ReflectFieldReference {
        field,
        access_flags: None,
    })
}

pub(super) fn reflect_bootstrap_field(
    class_descriptor: &str,
    field_name: &str,
) -> Option<DexFieldId> {
    if class_descriptor == "Landroid/os/Build$VERSION;" && field_name == "SDK_INT" {
        return Some(DexFieldId {
            class_descriptor: class_descriptor.to_owned(),
            type_descriptor: "I".to_owned(),
            name: field_name.to_owned(),
        });
    }

    if class_descriptor == "Lsun/misc/Unsafe;" && field_name == "theUnsafe" {
        return Some(DexFieldId {
            class_descriptor: class_descriptor.to_owned(),
            type_descriptor: "Lsun/misc/Unsafe;".to_owned(),
            name: field_name.to_owned(),
        });
    }

    None
}

pub(super) fn modifier_has_flag(invocation: &DexInvocation, flag: u32) -> Option<i32> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let DexValue::Int(modifiers) = invocation.arguments[0] else {
        return None;
    };

    let flag = i32::try_from(flag).ok()?;

    Some(i32::from((modifiers & flag) != 0))
}

pub(super) fn reflect_method_invoke(invocation: &DexInvocation) -> Option<()> {
    if invocation.arguments.len() != 3 {
        return None;
    }

    match &invocation.arguments[0] {
        DexValue::Object(_) | DexValue::Reference(_) => {}
        DexValue::Uninitialized
        | DexValue::Null
        | DexValue::Int(_)
        | DexValue::Long(_)
        | DexValue::Float(_)
        | DexValue::String(_) => return None,
    }

    match &invocation.arguments[1] {
        DexValue::Object(_) | DexValue::Reference(_) | DexValue::Null | DexValue::Int(0) => {}
        DexValue::Uninitialized
        | DexValue::Int(_)
        | DexValue::Long(_)
        | DexValue::Float(_)
        | DexValue::String(_) => return None,
    }

    match &invocation.arguments[2] {
        DexValue::Object(_) | DexValue::Reference(_) | DexValue::Null | DexValue::Int(0) => {
            Some(())
        }
        DexValue::Uninitialized
        | DexValue::Int(_)
        | DexValue::Long(_)
        | DexValue::Float(_)
        | DexValue::String(_) => None,
    }
}

pub(super) fn package_get_name(invocation: &DexInvocation) -> Option<String> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    let DexValue::Reference(reference) = &invocation.arguments[0] else {
        return None;
    };

    reference
        .strip_prefix("Ljava/lang/Package;:")
        .map(str::to_owned)
}

pub(super) fn class_reference_descriptor(invocation: &DexInvocation) -> Option<&str> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    class_reference_descriptor_from_value(&invocation.arguments[0])
}

pub(super) fn class_reference_descriptor_from_value(value: &DexValue) -> Option<&str> {
    match value {
        DexValue::Reference(reference) => reference.strip_prefix("Ljava/lang/Class;:"),
        DexValue::Object(object) if object.class_descriptor.as_ref() == "Ljava/lang/Class;" => {
            Some(object.class_descriptor.as_ref())
        }
        DexValue::Uninitialized
        | DexValue::Null
        | DexValue::Int(_)
        | DexValue::Long(_)
        | DexValue::Float(_)
        | DexValue::String(_)
        | DexValue::Object(_) => None,
    }
}

pub(super) fn object_get_class(invocation: &DexInvocation) -> Option<DexValue> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    if invocation.arguments[0] == DexValue::Null {
        return Some(DexValue::Null);
    }

    let descriptor = value_class_descriptor(&invocation.arguments[0])?;

    Some(DexValue::Reference(std::rc::Rc::from(format!(
        "Ljava/lang/Class;:{descriptor}"
    ))))
}

pub(super) fn object_hash_code(invocation: &DexInvocation) -> Option<i32> {
    if invocation.arguments.len() != 1 {
        return None;
    }

    Some(stable_hash_i32(&map_identity_key(&invocation.arguments[0])))
}

fn is_boot_class_path_package_descriptor(descriptor: &str) -> bool {
    // cite: art class_linker.cc#FindClass
    [
        "Ljava/",
        "Ljavax/",
        "Landroid/",
        "Ldalvik/",
        "Llibcore/",
        "Lsun/",
        "Lorg/json/",
        "Lorg/xml/",
        "Lorg/w3c/",
        "Lcom/android/",
    ]
    .iter()
    .any(|prefix| descriptor.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class_get_name_method() -> DexMethodId {
        DexMethodId {
            class_descriptor: "Ljava/lang/Class;".to_owned(),
            name: "getName".to_owned(),
            proto: crate::dex::DexProto {
                shorty: "L".to_owned(),
                return_type: "Ljava/lang/String;".to_owned(),
                parameters: Vec::new(),
            },
        }
    }

    fn class_invocation(receiver: DexValue) -> DexInvocation {
        DexInvocation {
            kind: DexInvokeKind::Virtual,
            range: false,
            method_index: 0,
            argument_registers: Default::default(),
            arguments: smallvec::smallvec![receiver],
        }
    }

    fn class_reference(descriptor: &str) -> DexValue {
        DexValue::Reference(std::rc::Rc::from(format!("Ljava/lang/Class;:{descriptor}")))
    }

    fn class_object() -> DexValue {
        DexValue::Object(DexObjectRef {
            id: 1,
            class_descriptor: std::rc::Rc::from("Ljava/lang/Class;"),
        })
    }

    fn class_name(receiver: DexValue) -> Option<DexExecutionResult> {
        let program = DexProgram::new(Vec::new());

        program.invoke_builtin_method(&class_get_name_method(), Some(&class_invocation(receiver)))
    }

    #[test]
    fn art_class_cc_compute_name_returns_binary_name_for_class_reference() {
        assert_eq!(
            class_name(class_reference("Landroidx/work/Worker;")),
            Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from("androidx.work.Worker")
            )))
        );
        assert_eq!(
            class_name(class_reference("Ljava/lang/String;")),
            Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from("java.lang.String")
            )))
        );
    }

    #[test]
    fn art_class_cc_compute_name_returns_keyword_for_primitive_class_reference() {
        for (descriptor, expected) in [
            ("Z", "boolean"),
            ("B", "byte"),
            ("C", "char"),
            ("S", "short"),
            ("I", "int"),
            ("J", "long"),
            ("F", "float"),
            ("D", "double"),
            ("V", "void"),
        ] {
            assert_eq!(
                class_name(class_reference(descriptor)),
                Some(DexExecutionResult::Value(DexValue::String(
                    std::rc::Rc::from(expected)
                ))),
                "descriptor {descriptor}"
            );
        }
    }

    #[test]
    fn art_class_cc_compute_name_returns_dotted_array_descriptor_for_array_class_reference() {
        assert_eq!(
            class_name(class_reference("[Ljava/lang/String;")),
            Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from("[Ljava.lang.String;")
            )))
        );
        assert_eq!(
            class_name(class_reference("[I")),
            Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from("[I")
            )))
        );
    }

    #[test]
    fn art_class_cc_compute_name_returns_binary_name_for_allocated_class_object() {
        assert_eq!(
            class_name(class_object()),
            Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from("java.lang.Class")
            )))
        );
    }

    #[test]
    fn art_class_cc_compute_name_returns_none_for_non_class_receiver() {
        assert_eq!(
            class_name(DexValue::Object(DexObjectRef {
                id: 2,
                class_descriptor: std::rc::Rc::from("Lcom/example/NotAClass;"),
            })),
            None
        );
        assert_eq!(class_name(DexValue::Int(7)), None);
        assert_eq!(class_name(DexValue::Null), None);
    }

    // cite: frameworks-base SpannableString.java#SpannableString
    // cite: frameworks-base Spannable.java#Spannable
    // cite: frameworks-base Spanned.java#Spanned
    // cite: frameworks-base GetChars.java#GetChars
    #[test]
    fn frameworks_base_spannable_string_matches_its_documented_supertypes() {
        let program = DexProgram::new(Vec::new());
        let value = DexValue::Object(DexObjectRef {
            id: 3,
            class_descriptor: std::rc::Rc::from("Landroid/text/SpannableString;"),
        });

        for target in [
            "Landroid/text/Spannable;",
            "Landroid/text/Spanned;",
            "Ljava/lang/CharSequence;",
            "Landroid/text/GetChars;",
            "Landroid/text/SpannableStringInternal;",
            "Ljava/lang/Object;",
        ] {
            assert!(program.value_matches_type(&value, target), "{target}");
        }
        assert!(!program.value_matches_type(&value, "Ljava/lang/Appendable;"));
        assert!(!program.value_matches_type(&value, "Landroid/text/Editable;"));
        assert!(!program.value_matches_type(&value, "Ljava/lang/Comparable;"));
    }

    // cite: frameworks-base SpannableStringBuilder.java#SpannableStringBuilder
    // cite: frameworks-base Editable.java#Editable
    // cite: frameworks-base SpannedString.java#SpannedString
    #[test]
    fn frameworks_base_android_text_editable_types_match_their_documented_supertypes() {
        let program = DexProgram::new(Vec::new());

        for (candidate, target) in [
            (
                "Landroid/text/SpannableStringBuilder;",
                "Landroid/text/Editable;",
            ),
            (
                "Landroid/text/SpannableStringBuilder;",
                "Landroid/text/Spannable;",
            ),
            (
                "Landroid/text/SpannableStringBuilder;",
                "Landroid/text/Spanned;",
            ),
            (
                "Landroid/text/SpannableStringBuilder;",
                "Landroid/text/GetChars;",
            ),
            (
                "Landroid/text/SpannableStringBuilder;",
                "Ljava/lang/CharSequence;",
            ),
            (
                "Landroid/text/SpannableStringBuilder;",
                "Ljava/lang/Appendable;",
            ),
            ("Landroid/text/SpannedString;", "Landroid/text/Spanned;"),
            ("Landroid/text/SpannedString;", "Landroid/text/GetChars;"),
            ("Landroid/text/SpannedString;", "Ljava/lang/CharSequence;"),
            ("Landroid/text/Editable;", "Landroid/text/Spannable;"),
            ("Landroid/text/Editable;", "Landroid/text/Spanned;"),
            ("Landroid/text/Editable;", "Landroid/text/GetChars;"),
            ("Landroid/text/Editable;", "Ljava/lang/CharSequence;"),
            ("Landroid/text/Editable;", "Ljava/lang/Appendable;"),
        ] {
            assert!(
                program.descriptor_matches_type(candidate, target),
                "{candidate} {target}"
            );
        }

        assert!(!program
            .descriptor_matches_type("Landroid/text/SpannedString;", "Landroid/text/Spannable;"));
        assert!(!program
            .descriptor_matches_type("Landroid/text/SpannedString;", "Landroid/text/Editable;"));
        assert!(!program.descriptor_matches_type(
            "Landroid/text/SpannableStringBuilder;",
            "Landroid/text/SpannedString;"
        ));
    }
}
