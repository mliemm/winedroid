use super::super::*;

impl DexProgram {
    pub(super) fn invoke_java_reflection_builtin(
        &self,
        method: &DexMethodId,
        invocation: Option<&DexInvocation>,
    ) -> Option<DexExecutionResult> {
        if let Some(result) = self.invoke_reflect_array_builtin(method, invocation) {
            return Some(result);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "toString"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;
            let value = self.class_to_string(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getName"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;
            let Some(value) = class_get_name(invocation) else {
                record_class_receiver_primitive("Class.getName", invocation);
                return None;
            };

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getTypeParameters"
            && method
                .proto
                .descriptor_is("()[Ljava/lang/reflect/TypeVariable;")
        {
            let invocation = invocation?;

            return self.class_type_parameters(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/ParameterizedType;"
            && method.name == "getActualTypeArguments"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.parameterized_type_arguments(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/ParameterizedType;"
            && method.name == "getRawType"
            && method.proto.descriptor_is("()Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.parameterized_type_raw_type(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/ParameterizedType;"
            && method.name == "getOwnerType"
            && method.proto.descriptor_is("()Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.parameterized_type_owner_type(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/GenericArrayType;"
            && method.name == "getGenericComponentType"
            && method.proto.descriptor_is("()Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.generic_array_component_type(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/WildcardType;"
            && method.name == "getUpperBounds"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.wildcard_upper_bounds(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/WildcardType;"
            && method.name == "getLowerBounds"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.wildcard_lower_bounds(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/TypeVariable;"
            && method.name == "getName"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;

            return self.type_variable_name(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/TypeVariable;"
            && method.name == "getBounds"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.type_variable_bounds(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/TypeVariable;"
            && method.name == "getGenericDeclaration"
            && method
                .proto
                .descriptor_is("()Ljava/lang/reflect/GenericDeclaration;")
        {
            let invocation = invocation?;

            return self.type_variable_declaration(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getCanonicalName"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;
            let value = class_get_name(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getSimpleName"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;
            let value = class_get_simple_name(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "asSubclass"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Class;)Ljava/lang/Class;")
        {
            // cite: libcore Class.java#asSubclass
            let invocation = invocation?;
            let class = class_reference_descriptor_from_value(&invocation.arguments[0])?;
            let superclass = class_reference_descriptor_from_value(&invocation.arguments[1])?;
            let class_value = DexValue::Reference(std::rc::Rc::from(class));
            if !self.value_matches_type(&class_value, superclass) {
                return Some(DexExecutionResult::Throw(
                    self.allocate_object("Ljava/lang/ClassCastException;".to_owned()),
                ));
            }

            return Some(DexExecutionResult::Value(invocation.arguments[0].clone()));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getClassLoader"
            && method.proto.descriptor_is("()Ljava/lang/ClassLoader;")
        {
            let invocation = invocation?;
            let value = self.class_get_class_loader(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/ClassLoader;"
            && method.name == "loadClass"
            && method
                .proto
                .descriptor_is("(Ljava/lang/String;)Ljava/lang/Class;")
        {
            let invocation = invocation?;
            return self.class_loader_load_class(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getPackage"
            && method.proto.descriptor_is("()Ljava/lang/Package;")
        {
            let invocation = invocation?;
            let value = class_get_package(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getConstructors"
            && method
                .proto
                .descriptor_is("()[Ljava/lang/reflect/Constructor;")
        {
            let invocation = invocation?;
            let value = self.class_get_constructors(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Proxy;"
            && method.name == "newProxyInstance"
            && method.proto.descriptor()
                == "(Ljava/lang/ClassLoader;[Ljava/lang/Class;Ljava/lang/reflect/InvocationHandler;)Ljava/lang/Object;"
        {
            let invocation = invocation?;

            return self.new_dynamic_proxy_instance(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/Proxy;"
            && method.name == "getInvocationHandler"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;)Ljava/lang/reflect/InvocationHandler;")
        {
            let invocation = invocation?;

            return self.proxy_get_invocation_handler(invocation);
        }

        if method.class_descriptor == "Ljava/lang/reflect/Proxy;"
            && method.name == "isProxyClass"
            && method.proto.descriptor_is("(Ljava/lang/Class;)Z")
        {
            let invocation = invocation?;

            return self.proxy_is_proxy_class(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/lang/reflect/Constructor;",
            "getModifiers",
            "()I",
        ) {
            let invocation = invocation?;
            let value = self.constructor_get_modifiers(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Constructor;"
            && method.name == "getParameterTypes"
            && method.proto.descriptor_is("()[Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = self.constructor_get_parameter_types(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getDeclaredConstructor"
            && method
                .proto
                .descriptor_is("([Ljava/lang/Class;)Ljava/lang/reflect/Constructor;")
        {
            let invocation = invocation?;
            let value = class_get_declared_constructor(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getConstructor"
            && method
                .proto
                .descriptor_is("([Ljava/lang/Class;)Ljava/lang/reflect/Constructor;")
        {
            let invocation = invocation?;
            let value = class_get_declared_constructor(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getMethod"
            && method.proto.descriptor()
                == "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;"
        {
            let invocation = invocation?;
            let method_name = self.string_text(invocation.arguments.get(1)?)?;
            let value = class_get_method(invocation, &method_name)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getDeclaredMethod"
            && method.proto.descriptor()
                == "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;"
        {
            let invocation = invocation?;
            let method_name = self.string_text(invocation.arguments.get(1)?)?;
            let value = class_get_method(invocation, &method_name)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getField"
            && method
                .proto
                .descriptor_is("(Ljava/lang/String;)Ljava/lang/reflect/Field;")
        {
            let invocation = invocation?;
            let value = class_get_field(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getDeclaredField"
            && method
                .proto
                .descriptor_is("(Ljava/lang/String;)Ljava/lang/reflect/Field;")
        {
            let invocation = invocation?;

            return self.class_get_declared_field(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getDeclaredFields"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Field;")
        {
            let invocation = invocation?;
            let value = self.class_get_declared_fields(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getDeclaredMethods"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Method;")
        {
            let invocation = invocation?;
            let value = self.class_get_declared_methods(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getMethods"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Method;")
        {
            let invocation = invocation?;
            let value = self.class_get_methods(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getInterfaces"
            && method.proto.descriptor_is("()[Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = self.class_get_interfaces(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getGenericInterfaces"
            && method.proto.descriptor_is("()[Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.class_generic_interfaces(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getSuperclass"
            && method.proto.descriptor_is("()Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = self.class_get_superclass(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getGenericSuperclass"
            && method.proto.descriptor_is("()Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;

            return self.class_generic_superclass(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getEnclosingClass"
            && method.proto.descriptor_is("()Ljava/lang/Class;")
        {
            let invocation = invocation?;

            return self.class_get_enclosing_class(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getDeclaringClass"
            && method.proto.descriptor_is("()Ljava/lang/Class;")
        {
            let invocation = invocation?;

            return self.class_get_declaring_class(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getComponentType"
            && method.proto.descriptor_is("()Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = class_get_component_type(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isAssignableFrom"
            && method.proto.descriptor_is("(Ljava/lang/Class;)Z")
        {
            let invocation = invocation?;
            let value = self.class_is_assignable_from(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "cast"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;)Ljava/lang/Object;")
        {
            let invocation = invocation?;
            return self.class_cast(invocation);
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getModifiers"
            && method.proto.descriptor_is("()I")
        {
            let invocation = invocation?;
            let value = self.class_get_modifiers(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore Class.java#getAnnotation
        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "getAnnotation"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Class;)Ljava/lang/annotation/Annotation;")
        {
            let invocation = invocation?;
            let value = self.class_get_annotation(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isAnonymousClass"
            && method.proto.descriptor_is("()Z")
        {
            return Some(DexExecutionResult::Int(0));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isLocalClass"
            && method.proto.descriptor_is("()Z")
        {
            return Some(DexExecutionResult::Int(0));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isMemberClass"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = class_is_member_class(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isArray"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = class_is_array(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isPrimitive"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = class_is_primitive(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isInterface"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = self.class_is_interface(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/Class;"
            && method.name == "isInstance"
            && method.proto.descriptor_is("(Ljava/lang/Object;)Z")
        {
            let invocation = invocation?;
            let value = self.class_is_instance(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/Package;"
            && method.name == "getName"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;
            let value = package_get_name(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        if method.class_descriptor == "Ljava/lang/reflect/AccessibleObject;"
            && method.name == "isAccessible"
            && method.proto.descriptor_is("()Z")
        {
            return Some(DexExecutionResult::Int(0));
        }

        if method.class_descriptor == "Ljava/lang/reflect/AccessibleObject;"
            && method.name == "setAccessible"
            && method.proto.descriptor_is("(Z)V")
        {
            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/lang/reflect/AccessibleObject;"
            && method.name == "getAnnotations"
            && method
                .proto
                .descriptor_is("()[Ljava/lang/annotation/Annotation;")
        {
            let value = self
                .allocate_filled_array("[Ljava/lang/annotation/Annotation;".to_owned(), Vec::new());

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Method;"
            && method.name == "invoke"
            && method.proto.descriptor()
                == "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;"
        {
            let invocation = invocation?;
            let value = self.reflect_method_invoke(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Method;"
            && method.name == "getName"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;
            let value = reflect_method_get_name(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Method;"
            && method.name == "getDeclaringClass"
            && method.proto.descriptor_is("()Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = reflect_method_get_declaring_class(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/lang/reflect/Method;",
            "getDefaultValue",
            "()Ljava/lang/Object;",
        ) {
            // cite: libcore Method.java#getDefaultValue
            // cite: art java_lang_reflect_Method.cc#Method_getDefaultValue
            let invocation = invocation?;
            let (class_descriptor, _) = reflect_method_reference(invocation.arguments.first()?)?;
            let loaded_class = self.load_class(class_descriptor)?;
            if loaded_class.class_def.access_flags & JAVA_ACC_ANNOTATION != 0 {
                return None;
            }

            return Some(DexExecutionResult::Value(DexValue::Null));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Method;"
            && method.name == "getParameterTypes"
            && method.proto.descriptor_is("()[Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = self.method_get_parameter_types(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Method;"
            && method.name == "getReturnType"
            && method.proto.descriptor_is("()Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = self.reflect_method_get_return_type(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "getInt"
            && method.proto.descriptor_is("(Ljava/lang/Object;)I")
        {
            let invocation = invocation?;
            let value = self.reflect_field_get_int(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "get"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;)Ljava/lang/Object;")
        {
            let invocation = invocation?;
            let value = self.reflect_field_get(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "set"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;Ljava/lang/Object;)V")
        {
            let invocation = invocation?;
            self.reflect_field_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "getName"
            && method.proto.descriptor_is("()Ljava/lang/String;")
        {
            let invocation = invocation?;
            let value = reflect_field_get_name(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "getType"
            && method.proto.descriptor_is("()Ljava/lang/Class;")
        {
            let invocation = invocation?;
            let value = reflect_field_get_type(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "getGenericType"
            && method.proto.descriptor_is("()Ljava/lang/reflect/Type;")
        {
            let invocation = invocation?;
            let value = reflect_field_get_type(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "getModifiers"
            && method.proto.descriptor_is("()I")
        {
            let invocation = invocation?;
            let value = reflect_field_get_modifiers(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "isSynthetic"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = reflect_field_is_synthetic(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "getAnnotation"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Class;)Ljava/lang/annotation/Annotation;")
        {
            return Some(DexExecutionResult::Value(DexValue::Null));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "setAccessible"
            && method.proto.descriptor_is("(Z)V")
        {
            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "isAccessible"
            && method.proto.descriptor_is("()Z")
        {
            return Some(DexExecutionResult::Int(0));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "equals"
            && method.proto.descriptor_is("(Ljava/lang/Object;)Z")
        {
            let invocation = invocation?;
            let value = reflect_field_equals(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Field;"
            && method.name == "hashCode"
            && method.proto.descriptor_is("()I")
        {
            let invocation = invocation?;
            let value = reflect_field_hash_code(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Modifier;"
            && method.name == "isAbstract"
            && method.proto.descriptor_is("(I)Z")
        {
            let invocation = invocation?;
            let value = modifier_has_flag(invocation, JAVA_ACC_ABSTRACT)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Modifier;"
            && method.name == "isStatic"
            && method.proto.descriptor_is("(I)Z")
        {
            let invocation = invocation?;
            let value = modifier_has_flag(invocation, DEX_ACC_STATIC)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Modifier;"
            && method.name == "isTransient"
            && method.proto.descriptor_is("(I)Z")
        {
            let invocation = invocation?;
            let value = modifier_has_flag(invocation, JAVA_ACC_TRANSIENT)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Modifier;"
            && method.name == "isFinal"
            && method.proto.descriptor_is("(I)Z")
        {
            let invocation = invocation?;
            let value = modifier_has_flag(invocation, JAVA_ACC_FINAL)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Modifier;"
            && method.name == "isPrivate"
            && method.proto.descriptor_is("(I)Z")
        {
            let invocation = invocation?;
            let value = modifier_has_flag(invocation, JAVA_ACC_PRIVATE)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Modifier;"
            && method.name == "isProtected"
            && method.proto.descriptor_is("(I)Z")
        {
            let invocation = invocation?;
            let value = modifier_has_flag(invocation, JAVA_ACC_PROTECTED)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/lang/reflect/Modifier;"
            && method.name == "isPublic"
            && method.proto.descriptor_is("(I)Z")
        {
            let invocation = invocation?;
            let value = modifier_has_flag(invocation, JAVA_ACC_PUBLIC)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/TimeUnit;"
            && matches!(method.name.as_str(), "toMillis" | "toNanos")
            && method.proto.descriptor_is("(J)J")
        {
            let invocation = invocation?;
            let value = if method.name == "toMillis" {
                time_unit_to_millis(invocation)?
            } else {
                time_unit_to_nanos(invocation)?
            };

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/TimeUnit;",
            "convert",
            "(JLjava/util/concurrent/TimeUnit;)J",
        ) {
            let invocation = invocation?;
            let value = time_unit_convert(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        None
    }

    // cite: libcore Array.java#newInstance, getLength, get, getBoolean, getByte, getChar, getShort, getInt, getLong, getFloat, getDouble, set, setBoolean, setByte, setChar, setShort, setInt, setLong, setFloat, setDouble
    fn invoke_reflect_array_builtin(
        &self,
        method: &DexMethodId,
        invocation: Option<&DexInvocation>,
    ) -> Option<DexExecutionResult> {
        if method.class_descriptor != "Ljava/lang/reflect/Array;" {
            return None;
        }
        let invocation = invocation?;
        if method.name == "newInstance"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Class;I)Ljava/lang/Object;")
        {
            let value = self.reflect_array_new_instance(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }
        if method.name == "getLength" && method.proto.descriptor_is("(Ljava/lang/Object;)I") {
            return self.reflect_array_get_length(invocation);
        }
        if method.name == "get"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;I)Ljava/lang/Object;")
        {
            return self.reflect_array_get(invocation);
        }
        if method.name == "set"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;ILjava/lang/Object;)V")
        {
            return self.reflect_array_set(invocation);
        }
        let getter = match method.name.as_str() {
            "getBoolean" => Some(ReflectArrayPrimitive::Boolean),
            "getByte" => Some(ReflectArrayPrimitive::Byte),
            "getChar" => Some(ReflectArrayPrimitive::Char),
            "getShort" => Some(ReflectArrayPrimitive::Short),
            "getInt" => Some(ReflectArrayPrimitive::Int),
            "getLong" => Some(ReflectArrayPrimitive::Long),
            "getFloat" => Some(ReflectArrayPrimitive::Float),
            "getDouble" => Some(ReflectArrayPrimitive::Double),
            _ => None,
        };
        if let Some(primitive) = getter {
            if method.proto.parameters.len() == 2
                && method.proto.parameters[0] == "Ljava/lang/Object;"
                && method.proto.parameters[1] == "I"
            {
                return self.reflect_array_get_primitive(invocation, primitive);
            }
        }
        let setter = match method.name.as_str() {
            "setBoolean" => Some(ReflectArrayPrimitive::Boolean),
            "setByte" => Some(ReflectArrayPrimitive::Byte),
            "setChar" => Some(ReflectArrayPrimitive::Char),
            "setShort" => Some(ReflectArrayPrimitive::Short),
            "setInt" => Some(ReflectArrayPrimitive::Int),
            "setLong" => Some(ReflectArrayPrimitive::Long),
            "setFloat" => Some(ReflectArrayPrimitive::Float),
            "setDouble" => Some(ReflectArrayPrimitive::Double),
            _ => None,
        };
        if let Some(primitive) = setter {
            if method.proto.parameters.len() == 3
                && method.proto.parameters[0] == "Ljava/lang/Object;"
                && method.proto.parameters[1] == "I"
                && method.proto.return_type == "V"
            {
                return self.reflect_array_set_primitive(invocation, primitive);
            }
        }

        None
    }
}

fn record_class_receiver_primitive(method: &str, invocation: &DexInvocation) {
    let Some(receiver) = invocation.arguments.first() else {
        return;
    };
    let primitive = format!("{method} receiver {}", class_receiver_shape(receiver));
    crate::missing::record(
        &primitive,
        &format!(
            "FIXME: {method} receiver is not a resolvable Class value\nreceiver: {receiver}\nnext missing primitive: {primitive}"
        ),
    );
}

fn class_receiver_shape(value: &DexValue) -> String {
    match value {
        DexValue::Object(object) => format!("object {}", object.class_descriptor),
        DexValue::Reference(reference) => format!("reference {reference}"),
        DexValue::String(_) => "string".to_owned(),
        DexValue::Null => "null".to_owned(),
        DexValue::Int(_) => "int".to_owned(),
        DexValue::Long(_) => "long".to_owned(),
        DexValue::Float(_) => "float".to_owned(),
        DexValue::Uninitialized => "uninitialized".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn array_method(name: &str, return_type: &str, parameters: &[&str]) -> DexMethodId {
        DexMethodId {
            class_descriptor: "Ljava/lang/reflect/Array;".to_owned(),
            name: name.to_owned(),
            proto: crate::dex::DexProto {
                shorty: String::new(),
                return_type: return_type.to_owned(),
                parameters: parameters.iter().map(|value| (*value).to_owned()).collect(),
            },
        }
    }

    fn array_invocation(arguments: Vec<DexValue>) -> DexInvocation {
        DexInvocation {
            kind: DexInvokeKind::Static,
            range: false,
            method_index: 0,
            argument_registers: Default::default(),
            arguments: arguments.into_iter().collect(),
        }
    }

    fn call(
        program: &DexProgram,
        method: &DexMethodId,
        arguments: Vec<DexValue>,
    ) -> Option<DexExecutionResult> {
        program.invoke_builtin_method(method, Some(&array_invocation(arguments)))
    }

    fn thrown_descriptor(result: Option<DexExecutionResult>) -> Option<String> {
        let Some(DexExecutionResult::Throw(exception)) = result else {
            return None;
        };
        let DexValue::Object(object) = exception else {
            return None;
        };

        Some(object.class_descriptor.to_string())
    }

    fn thrown_message(program: &DexProgram, result: Option<DexExecutionResult>) -> Option<String> {
        let Some(DexExecutionResult::Throw(exception)) = result else {
            return None;
        };
        let field = DexFieldId {
            class_descriptor: "Ljava/lang/Throwable;".to_owned(),
            type_descriptor: "Ljava/lang/String;".to_owned(),
            name: "detailMessage".to_owned(),
        };
        let DexValue::String(message) = program.read_stored_instance_field(&exception, &field)?
        else {
            return None;
        };

        Some(message.to_string())
    }

    fn int_array(program: &DexProgram, values: Vec<i32>) -> DexValue {
        program.allocate_filled_array(
            "[I".to_owned(),
            values.into_iter().map(DexValue::Int).collect(),
        )
    }

    fn string_array(program: &DexProgram, values: Vec<&str>) -> DexValue {
        program.allocate_filled_array(
            "[Ljava/lang/String;".to_owned(),
            values
                .into_iter()
                .map(|value| DexValue::String(std::rc::Rc::from(value)))
                .collect(),
        )
    }

    #[test]
    fn libcore_array_java_get_length_returns_length_for_object_and_primitive_arrays() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("getLength", "I", &["Ljava/lang/Object;"]);

        assert_eq!(
            call(
                &program,
                &method,
                vec![string_array(&program, vec!["a", "b", "c"])]
            ),
            Some(DexExecutionResult::Int(3))
        );
        assert_eq!(
            call(&program, &method, vec![int_array(&program, vec![4, 5])]),
            Some(DexExecutionResult::Int(2))
        );
    }

    #[test]
    fn libcore_array_java_get_length_throws_illegal_argument_exception_for_non_array() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("getLength", "I", &["Ljava/lang/Object;"]);
        let result = call(
            &program,
            &method,
            vec![DexValue::String(std::rc::Rc::from("not an array"))],
        );

        assert_eq!(
            thrown_descriptor(result.clone()),
            Some("Ljava/lang/IllegalArgumentException;".to_owned())
        );
        assert_eq!(
            thrown_message(&program, result),
            Some("Not an array: class java.lang.String".to_owned())
        );
    }

    #[test]
    fn libcore_array_java_get_length_throws_null_pointer_exception_for_null() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("getLength", "I", &["Ljava/lang/Object;"]);
        let result = call(&program, &method, vec![DexValue::Null]);

        assert_eq!(
            thrown_descriptor(result.clone()),
            Some("Ljava/lang/NullPointerException;".to_owned())
        );
        assert_eq!(
            thrown_message(&program, result),
            Some("array == null".to_owned())
        );
    }

    #[test]
    fn libcore_array_java_get_boxes_primitive_array_elements() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("get", "Ljava/lang/Object;", &["Ljava/lang/Object;", "I"]);

        assert_eq!(
            call(
                &program,
                &method,
                vec![int_array(&program, vec![7]), DexValue::Int(0)]
            ),
            Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/lang/Integer;:7")
            )))
        );
        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    program.allocate_filled_array("[Z".to_owned(), vec![DexValue::Int(1)]),
                    DexValue::Int(0)
                ]
            ),
            Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/lang/Boolean;:true")
            )))
        );
        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    program.allocate_filled_array("[J".to_owned(), vec![DexValue::Long(9)]),
                    DexValue::Int(0)
                ]
            ),
            Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/lang/Long;:9")
            )))
        );
    }

    #[test]
    fn libcore_array_java_get_returns_object_array_element() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("get", "Ljava/lang/Object;", &["Ljava/lang/Object;", "I"]);

        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    string_array(&program, vec!["first", "second"]),
                    DexValue::Int(1)
                ]
            ),
            Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from("second")
            )))
        );
    }

    #[test]
    fn libcore_array_java_get_throws_array_index_out_of_bounds_exception() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("get", "Ljava/lang/Object;", &["Ljava/lang/Object;", "I"]);
        let result = call(
            &program,
            &method,
            vec![int_array(&program, vec![1, 2]), DexValue::Int(2)],
        );

        assert_eq!(
            thrown_descriptor(result.clone()),
            Some("Ljava/lang/ArrayIndexOutOfBoundsException;".to_owned())
        );
        assert_eq!(
            thrown_message(&program, result),
            Some("length=2; index=2".to_owned())
        );
    }

    #[test]
    fn libcore_array_java_get_int_widens_byte_char_and_short() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("getInt", "I", &["Ljava/lang/Object;", "I"]);

        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    program.allocate_filled_array("[B".to_owned(), vec![DexValue::Int(-3)]),
                    DexValue::Int(0)
                ]
            ),
            Some(DexExecutionResult::Int(-3))
        );
        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    program.allocate_filled_array("[C".to_owned(), vec![DexValue::Int(0xffff)]),
                    DexValue::Int(0)
                ]
            ),
            Some(DexExecutionResult::Int(0xffff))
        );
        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    program.allocate_filled_array("[S".to_owned(), vec![DexValue::Int(-2)]),
                    DexValue::Int(0)
                ]
            ),
            Some(DexExecutionResult::Int(-2))
        );
    }

    #[test]
    fn libcore_array_java_get_boolean_throws_illegal_argument_exception_for_int_array() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("getBoolean", "Z", &["Ljava/lang/Object;", "I"]);
        let result = call(
            &program,
            &method,
            vec![int_array(&program, vec![1]), DexValue::Int(0)],
        );

        assert_eq!(
            thrown_descriptor(result.clone()),
            Some("Ljava/lang/IllegalArgumentException;".to_owned())
        );
        assert_eq!(
            thrown_message(&program, result),
            Some("Array has incompatible type: class [I".to_owned())
        );
    }

    #[test]
    fn libcore_array_java_set_writes_object_array_element_and_rejects_incompatible_type() {
        let program = DexProgram::new(Vec::new());
        let method = array_method(
            "set",
            "V",
            &["Ljava/lang/Object;", "I", "Ljava/lang/Object;"],
        );
        let array = string_array(&program, vec!["first", "second"]);

        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    array.clone(),
                    DexValue::Int(0),
                    DexValue::String(std::rc::Rc::from("replaced"))
                ]
            ),
            Some(DexExecutionResult::Void)
        );
        assert_eq!(
            program.read_array_value(&array, 0),
            Some(DexValue::String(std::rc::Rc::from("replaced")))
        );

        let result = call(
            &program,
            &method,
            vec![array, DexValue::Int(0), DexValue::Int(3)],
        );
        assert_eq!(
            thrown_descriptor(result.clone()),
            Some("Ljava/lang/IllegalArgumentException;".to_owned())
        );
        assert_eq!(
            thrown_message(&program, result),
            Some("Array has incompatible type: class [Ljava.lang.String;".to_owned())
        );
    }

    #[test]
    fn libcore_array_java_set_int_widens_to_long_float_and_double() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("setInt", "V", &["Ljava/lang/Object;", "I", "I"]);
        let long_array = program.allocate_filled_array("[J".to_owned(), vec![DexValue::Long(0)]);
        let float_array = program.allocate_filled_array("[F".to_owned(), vec![DexValue::Int(0)]);
        let double_array = program.allocate_filled_array("[D".to_owned(), vec![DexValue::Long(0)]);

        assert_eq!(
            call(
                &program,
                &method,
                vec![long_array.clone(), DexValue::Int(0), DexValue::Int(5)]
            ),
            Some(DexExecutionResult::Void)
        );
        assert_eq!(
            program.read_array_value(&long_array, 0),
            Some(DexValue::Long(5))
        );
        assert_eq!(
            call(
                &program,
                &method,
                vec![float_array.clone(), DexValue::Int(0), DexValue::Int(5)]
            ),
            Some(DexExecutionResult::Void)
        );
        assert_eq!(
            program.read_array_value(&float_array, 0),
            Some(DexValue::Int(5.0f32.to_bits() as i32))
        );
        assert_eq!(
            call(
                &program,
                &method,
                vec![double_array.clone(), DexValue::Int(0), DexValue::Int(5)]
            ),
            Some(DexExecutionResult::Void)
        );
        assert_eq!(
            program.read_array_value(&double_array, 0),
            Some(DexValue::Long(5.0f64.to_bits() as i64))
        );
    }

    #[test]
    fn libcore_array_java_set_byte_throws_illegal_argument_exception_for_char_array() {
        let program = DexProgram::new(Vec::new());
        let method = array_method("setByte", "V", &["Ljava/lang/Object;", "I", "B"]);
        let result = call(
            &program,
            &method,
            vec![
                program.allocate_filled_array("[C".to_owned(), vec![DexValue::Int(0)]),
                DexValue::Int(0),
                DexValue::Int(1),
            ],
        );

        assert_eq!(
            thrown_descriptor(result.clone()),
            Some("Ljava/lang/IllegalArgumentException;".to_owned())
        );
        assert_eq!(
            thrown_message(&program, result),
            Some("Array has incompatible type: class [C".to_owned())
        );
    }

    #[test]
    fn libcore_array_java_set_throws_illegal_argument_exception_for_null_on_primitive_array() {
        let program = DexProgram::new(Vec::new());
        let method = array_method(
            "set",
            "V",
            &["Ljava/lang/Object;", "I", "Ljava/lang/Object;"],
        );
        let result = call(
            &program,
            &method,
            vec![
                int_array(&program, vec![0]),
                DexValue::Int(0),
                DexValue::Null,
            ],
        );

        assert_eq!(
            thrown_descriptor(result.clone()),
            Some("Ljava/lang/IllegalArgumentException;".to_owned())
        );
        assert_eq!(
            thrown_message(&program, result),
            Some("Primitive array can't take null values.".to_owned())
        );
    }

    #[test]
    fn libcore_array_java_set_dispatches_boxed_wrapper_to_typed_setter() {
        let program = DexProgram::new(Vec::new());
        let method = array_method(
            "set",
            "V",
            &["Ljava/lang/Object;", "I", "Ljava/lang/Object;"],
        );
        let array = program.allocate_filled_array("[Z".to_owned(), vec![DexValue::Int(0)]);

        assert_eq!(
            call(
                &program,
                &method,
                vec![
                    array.clone(),
                    DexValue::Int(0),
                    DexValue::Reference(std::rc::Rc::from("Ljava/lang/Boolean;:true"))
                ]
            ),
            Some(DexExecutionResult::Void)
        );
        assert_eq!(program.read_array_value(&array, 0), Some(DexValue::Int(1)));
    }

    #[test]
    fn libcore_array_java_new_instance_allocates_primitive_and_object_arrays() {
        let program = DexProgram::new(Vec::new());
        let method = array_method(
            "newInstance",
            "Ljava/lang/Object;",
            &["Ljava/lang/Class;", "I"],
        );

        let Some(DexExecutionResult::Value(array)) = call(
            &program,
            &method,
            vec![
                DexValue::Reference(std::rc::Rc::from("Ljava/lang/Class;:I")),
                DexValue::Int(2),
            ],
        ) else {
            panic!("Array.newInstance should allocate an int array");
        };
        assert_eq!(program.array_length(&array), Some(2));
        assert_eq!(
            value_class_descriptor(&array),
            Some("[I"),
            "component descriptor"
        );
    }

    #[test]
    fn class_get_name_reports_receiver_shape_for_non_class_receiver() {
        let program = DexProgram::new(Vec::new());
        let method = DexMethodId {
            class_descriptor: "Ljava/lang/Class;".to_owned(),
            name: "getName".to_owned(),
            proto: crate::dex::DexProto {
                shorty: "L".to_owned(),
                return_type: "Ljava/lang/String;".to_owned(),
                parameters: Vec::new(),
            },
        };
        let receiver = DexValue::Object(DexObjectRef {
            id: 9,
            class_descriptor: std::rc::Rc::from("Lcom/example/NotAClass;"),
        });

        assert_eq!(
            program.invoke_builtin_method(&method, Some(&array_invocation(vec![receiver]))),
            None
        );
        assert!(
            crate::missing::recorded_entries().iter().any(|entry| entry
                .primitive
                .starts_with("Class.getName receiver object Lcom/example/NotAClass;")),
            "missing primitive should name the receiver shape"
        );
    }
}
