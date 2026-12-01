use super::super::java_regex_engine::JavaRegex;
use super::super::java_text::{
    regex_capture_groups, regex_matcher_group_key, regex_matcher_key, translate_java_regex_quoting,
};
use super::super::*;

const REGEX_SEARCH_EXHAUSTED: usize = usize::MAX;

// cite: libcore Pattern.java#CASE_INSENSITIVE, COMMENTS, MULTILINE, LITERAL, DOTALL
const PATTERN_CASE_INSENSITIVE: i32 = 0x02;
const PATTERN_COMMENTS: i32 = 0x04;
const PATTERN_MULTILINE: i32 = 0x08;
const PATTERN_LITERAL: i32 = 0x10;
const PATTERN_DOTALL: i32 = 0x20;
// cite: libcore Pattern.java#CANON_EQ, UNICODE_CHARACTER_CLASS, ALL_FLAGS
const PATTERN_CANON_EQ: i32 = 0x80;
const PATTERN_UNICODE_CHARACTER_CLASS: i32 = 0x100;
const PATTERN_ALL_FLAGS: i32 = 0x1ff;

impl DexProgram {
    pub(super) fn invoke_java_regex_util_builtin(
        &self,
        method: &DexMethodId,
        invocation: Option<&DexInvocation>,
    ) -> Option<DexExecutionResult> {
        // cite: libcore Pattern.java#compile
        if method.matches_any_builtin_signature(
            "Ljava/util/regex/Pattern;",
            "compile",
            &[
                "(Ljava/lang/String;)Ljava/util/regex/Pattern;",
                "(Ljava/lang/String;I)Ljava/util/regex/Pattern;",
            ],
        ) {
            let invocation = invocation?;

            return self.java_regex_pattern_compile(invocation);
        }

        // cite: libcore Pattern.java#quote
        if method.matches_builtin_signature(
            "Ljava/util/regex/Pattern;",
            "quote",
            "(Ljava/lang/String;)Ljava/lang/String;",
        ) {
            let invocation = invocation?;
            let DexValue::String(value) = invocation.arguments.first()? else {
                return None;
            };

            let quoted = if value.contains("\\E") {
                let mut quoted = String::with_capacity(value.len() * 2);
                quoted.push_str("\\Q");
                let mut rest: &str = value.as_ref();
                while let Some(index) = rest.find("\\E") {
                    quoted.push_str(&rest[..index]);
                    quoted.push_str("\\E\\\\E\\Q");
                    rest = &rest[index + 2..];
                }
                quoted.push_str(rest);
                quoted.push_str("\\E");
                quoted
            } else {
                format!("\\Q{value}\\E")
            };

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(quoted),
            )));
        }

        // cite: libcore Pattern.java#matcher
        if method.matches_builtin_signature(
            "Ljava/util/regex/Pattern;",
            "matcher",
            "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;",
        ) {
            let invocation = invocation?;
            let value = self.java_regex_pattern_matcher(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        // cite: libcore Pattern.java#split
        if method.matches_any_builtin_signature(
            "Ljava/util/regex/Pattern;",
            "split",
            &[
                "(Ljava/lang/CharSequence;)[Ljava/lang/String;",
                "(Ljava/lang/CharSequence;I)[Ljava/lang/String;",
            ],
        ) {
            let invocation = invocation?;
            let value = self.java_regex_pattern_split(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        // cite: libcore Pattern.java#pattern, toString
        if method.matches_builtin_signature(
            "Ljava/util/regex/Pattern;",
            "pattern",
            "()Ljava/lang/String;",
        ) || method.matches_builtin_signature(
            "Ljava/util/regex/Pattern;",
            "toString",
            "()Ljava/lang/String;",
        ) {
            let invocation = invocation?;
            let value = self.java_regex_pattern_text(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::String(
                std::rc::Rc::from(value),
            )));
        }

        // cite: libcore Pattern.java#flags
        if method.matches_builtin_signature("Ljava/util/regex/Pattern;", "flags", "()I") {
            let invocation = invocation?;
            let value = self.java_regex_pattern_flags(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore Matcher.java#pattern
        if method.matches_builtin_signature(
            "Ljava/util/regex/Matcher;",
            "pattern",
            "()Ljava/util/regex/Pattern;",
        ) {
            let invocation = invocation?;
            let value = self.java_regex_matcher_pattern(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        // cite: libcore Matcher.java#find
        if method.matches_builtin_signature("Ljava/util/regex/Matcher;", "find", "()Z") {
            let invocation = invocation?;
            let value = self.java_regex_matcher_find(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore Matcher.java#find
        if method.matches_builtin_signature("Ljava/util/regex/Matcher;", "find", "(I)Z") {
            let invocation = invocation?;

            return self.java_regex_matcher_find_from(invocation);
        }

        // cite: libcore Matcher.java#matches
        if method.matches_builtin_signature("Ljava/util/regex/Matcher;", "matches", "()Z") {
            let invocation = invocation?;
            let value = self.java_regex_matcher_anchored(invocation, true)?;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore Matcher.java#lookingAt
        if method.matches_builtin_signature("Ljava/util/regex/Matcher;", "lookingAt", "()Z") {
            let invocation = invocation?;
            let value = self.java_regex_matcher_anchored(invocation, false)?;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore Matcher.java#group
        if method.matches_any_builtin_signature(
            "Ljava/util/regex/Matcher;",
            "group",
            &["()Ljava/lang/String;", "(I)Ljava/lang/String;"],
        ) {
            let invocation = invocation?;

            return self.java_regex_matcher_group(invocation);
        }

        // cite: libcore Matcher.java#groupCount
        if method.matches_builtin_signature("Ljava/util/regex/Matcher;", "groupCount", "()I") {
            let invocation = invocation?;
            let value = self.java_regex_matcher_group_count(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore Matcher.java#start
        if method.matches_any_builtin_signature(
            "Ljava/util/regex/Matcher;",
            "start",
            &["()I", "(I)I"],
        ) {
            let invocation = invocation?;

            return self.java_regex_matcher_boundary(invocation, true);
        }

        // cite: libcore Matcher.java#end
        if method.matches_any_builtin_signature(
            "Ljava/util/regex/Matcher;",
            "end",
            &["()I", "(I)I"],
        ) {
            let invocation = invocation?;

            return self.java_regex_matcher_boundary(invocation, false);
        }

        // cite: libcore Matcher.java#reset
        if method.matches_any_builtin_signature(
            "Ljava/util/regex/Matcher;",
            "reset",
            &[
                "()Ljava/util/regex/Matcher;",
                "(Ljava/lang/CharSequence;)Ljava/util/regex/Matcher;",
            ],
        ) {
            let invocation = invocation?;
            let value = self.java_regex_matcher_reset(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        // cite: libcore Matcher.java#replaceAll
        if method.matches_builtin_signature(
            "Ljava/util/regex/Matcher;",
            "replaceAll",
            "(Ljava/lang/String;)Ljava/lang/String;",
        ) {
            let invocation = invocation?;

            return self.java_regex_matcher_replace(invocation, false);
        }

        // cite: libcore Matcher.java#replaceFirst
        if method.matches_builtin_signature(
            "Ljava/util/regex/Matcher;",
            "replaceFirst",
            "(Ljava/lang/String;)Ljava/lang/String;",
        ) {
            let invocation = invocation?;

            return self.java_regex_matcher_replace(invocation, true);
        }

        if let Some(result) = self.calendar_builtin(method, invocation) {
            return Some(result);
        }

        if method.matches_builtin_signature("Lo8/a;", "a", "()Ljava/util/Random;") {
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/util/Random;.bootstrap"),
            )));
        }

        if method.matches_builtin_signature("LB1/a;", "a", "()Ljava/util/Random;") {
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/util/Random;.bootstrap"),
            )));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ThreadLocalRandom;",
            "current",
            "()Ljava/util/concurrent/ThreadLocalRandom;",
        ) {
            // cite: libcore ThreadLocalRandom.java#current
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/util/Random;.bootstrap"),
            )));
        }

        if method.class_descriptor == "Ljava/util/Random;"
            && method.name == "<init>"
            && matches!(method.proto.descriptor().as_str(), "()V" | "(J)V")
        {
            // cite: libcore Random.java#Random
            if let Some(invocation) = invocation {
                self.initialize_random(invocation).ok()??;
            }
            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature("Ljava/security/SecureRandom;", "<init>", "()V") {
            // cite: libcore SecureRandom.java#SecureRandom
            let invocation = invocation?;
            let mut seed = [0u8; 8];
            crate::host_system::random_bytes(&mut seed).ok()?;
            let seeded = DexInvocation {
                arguments: smallvec::smallvec![
                    invocation.arguments.first()?.clone(),
                    DexValue::Long(i64::from_ne_bytes(seed)),
                ],
                ..invocation.clone()
            };
            self.initialize_random(&seeded).ok()??;
            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature("Ljava/util/Random;", "nextInt", "()I")
            || method.matches_builtin_signature("Ljava/security/SecureRandom;", "nextInt", "()I")
        {
            let invocation = invocation?;
            // cite: libcore Random.java#nextInt, next
            let value = self.random_next_unbounded_int(invocation).ok()??;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature("Ljava/util/Random;", "nextLong", "()J")
            || method.matches_builtin_signature("Ljava/security/SecureRandom;", "nextLong", "()J")
        {
            let invocation = invocation?;
            // cite: libcore Random.java#nextLong, next
            let value = self.random_next_unbounded_long(invocation).ok()??;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature("Ljava/util/Random;", "nextFloat", "()F")
            || method.matches_builtin_signature("Ljava/security/SecureRandom;", "nextFloat", "()F")
        {
            let invocation = invocation?;
            // cite: libcore Random.java#nextFloat, next
            let value = self.random_next_float(invocation).ok()??;

            return Some(DexExecutionResult::Value(DexValue::Float(value)));
        }

        if method.matches_builtin_signature("Ljava/util/Random;", "nextDouble", "()D")
            || method.matches_builtin_signature("Ljava/security/SecureRandom;", "nextDouble", "()D")
        {
            let invocation = invocation?;
            // cite: libcore Random.java#nextDouble, next
            let value = self.random_next_double(invocation).ok()??;

            return Some(DexExecutionResult::Value(DexValue::Long(
                value.to_bits() as i64
            )));
        }

        if method.matches_builtin_signature("Ljava/util/Random;", "nextInt", "(I)I")
            || method.matches_builtin_signature("Ljava/security/SecureRandom;", "nextInt", "(I)I")
        {
            let invocation = invocation?;
            // cite: libcore Random.java#nextInt, next
            let value = self.random_next_int(invocation).ok()??;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore ThreadLocalRandom.java#nextInt, internalNextInt
        if method.class_descriptor == "Ljava/util/concurrent/ThreadLocalRandom;" {
            let invocation = invocation?;
            match method.proto.descriptor().as_str() {
                "()I" => {
                    let value = self.random_next_unbounded_int(invocation).ok()??;

                    return Some(DexExecutionResult::Int(value));
                }
                "(I)I" => {
                    let value = self.random_next_int(invocation).ok()??;

                    return Some(DexExecutionResult::Int(value));
                }
                "(II)I" => {
                    let DexValue::Int(origin) = invocation.arguments.get(1)? else {
                        return None;
                    };
                    let DexValue::Int(bound) = invocation.arguments.get(2)? else {
                        return None;
                    };
                    if origin >= bound {
                        return Some(DexExecutionResult::Throw(
                            self.allocate_object("Ljava/lang/IllegalArgumentException;".to_owned()),
                        ));
                    }
                    let ranged = DexInvocation {
                        arguments: smallvec::smallvec![
                            invocation.arguments[0].clone(),
                            DexValue::Int(bound - origin),
                        ],
                        ..invocation.clone()
                    };
                    let value = self.random_next_int(&ranged).ok()??;

                    return Some(DexExecutionResult::Int(origin + value));
                }
                _ => {}
            }
        }

        None
    }

    // cite: libcore Pattern.java#compile, Pattern, CANON_EQ, UNICODE_CHARACTER_CLASS, ALL_FLAGS
    fn java_regex_pattern_compile(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let (pattern, flags) = match invocation.arguments.as_slice() {
            [pattern] => (self.string_text(pattern)?, 0),
            [pattern, DexValue::Int(flags)] => (self.string_text(pattern)?, *flags),
            _ => return None,
        };

        if flags & PATTERN_CANON_EQ != 0 {
            return Some(self.java_regex_illegal_argument("CANON_EQ flag isn't supported"));
        }
        if flags & PATTERN_UNICODE_CHARACTER_CLASS != 0 {
            return Some(
                self.java_regex_illegal_argument("UNICODE_CHARACTER_CLASS flag not supported"),
            );
        }
        if flags & !PATTERN_ALL_FLAGS != 0 {
            return Some(self.java_regex_illegal_argument(&format!("Unknown flag 0x{flags:x}")));
        }

        if let Some(construct) = java_regex_unsupported_construct(&pattern) {
            self.refuse_java_regex_construct(&construct, &pattern);

            return None;
        }

        let effective_pattern = java_regex_effective_pattern(&pattern, flags);
        if JavaRegex::new(&effective_pattern).is_none() {
            let construct = java_regex_engine_rejection(&effective_pattern)
                .unwrap_or_else(|| "pattern the regex engine cannot compile".to_owned());
            self.refuse_java_regex_construct(&construct, &pattern);

            return None;
        }
        let capturing_group_count = java_regex_capturing_group_count(&effective_pattern)?;

        let pattern_object = self.allocate_object("Ljava/util/regex/Pattern;".to_owned());
        let pattern_key = map_identity_key(&pattern_object);
        self.runtime
            .borrow_mut()
            .regex_patterns
            .insert(pattern_key, effective_pattern);

        self.write_stored_instance_field(
            &pattern_object,
            &java_regex_pattern_text_field(),
            DexValue::String(std::rc::Rc::from(pattern)),
        )
        .then_some(())?;
        self.write_stored_instance_field(
            &pattern_object,
            &java_regex_pattern_flags_field(),
            DexValue::Int(flags),
        )
        .then_some(())?;
        self.write_stored_instance_field(
            &pattern_object,
            &java_regex_pattern_group_count_field(),
            DexValue::Int(i32::try_from(capturing_group_count).ok()?),
        )
        .then_some(())?;

        Some(DexExecutionResult::Value(pattern_object))
    }

    // cite: libcore Pattern.java#matcher
    fn java_regex_pattern_matcher(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let matcher = self.regex_pattern_matcher(invocation)?;
        let pattern_object = invocation.arguments.first()?.clone();

        self.write_stored_instance_field(
            &matcher,
            &java_regex_matcher_pattern_field(),
            pattern_object,
        )
        .then_some(())?;

        Some(matcher)
    }

    // cite: libcore Pattern.java#split
    fn java_regex_pattern_split(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let (pattern_object, input, limit) = match invocation.arguments.as_slice() {
            [pattern, input] => (pattern, self.char_sequence_text(input)?, 0),
            [pattern, input, DexValue::Int(limit)] => {
                (pattern, self.char_sequence_text(input)?, *limit)
            }
            _ => return None,
        };

        let pattern_key = map_identity_key(pattern_object);
        let effective_pattern = self
            .runtime
            .borrow()
            .regex_patterns
            .get(&pattern_key)?
            .clone();
        let regex = JavaRegex::new(&effective_pattern)?;
        let parts = java_regex_split(&regex, &input, limit, self.target_sdk_version)?;
        let values = parts
            .into_iter()
            .map(|part| DexValue::String(std::rc::Rc::from(part)))
            .collect();

        Some(self.allocate_filled_array("[Ljava/lang/String;".to_owned(), values))
    }

    // cite: libcore Pattern.java#pattern
    fn java_regex_pattern_text(&self, invocation: &DexInvocation) -> Option<String> {
        let pattern_object = invocation.arguments.first()?;
        let DexValue::String(pattern) =
            self.read_stored_instance_field(pattern_object, &java_regex_pattern_text_field())?
        else {
            return None;
        };

        Some(pattern.to_string())
    }

    // cite: libcore Pattern.java#flags
    fn java_regex_pattern_flags(&self, invocation: &DexInvocation) -> Option<i32> {
        let pattern_object = invocation.arguments.first()?;
        let DexValue::Int(flags) =
            self.read_stored_instance_field(pattern_object, &java_regex_pattern_flags_field())?
        else {
            return None;
        };

        Some(flags)
    }

    // cite: libcore Matcher.java#pattern
    fn java_regex_matcher_pattern(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let matcher = invocation.arguments.first()?;

        self.read_stored_instance_field(matcher, &java_regex_matcher_pattern_field())
    }

    // cite: libcore Matcher.java#find
    fn java_regex_matcher_find(&self, invocation: &DexInvocation) -> Option<i32> {
        let matcher_key = regex_matcher_key(invocation)?;
        let (_pattern, _input, search_start) = self.regex_matcher_search_snapshot(&matcher_key)?;
        if search_start == REGEX_SEARCH_EXHAUSTED {
            return Some(0);
        }

        self.java_regex_matcher_search(&matcher_key, search_start)
    }

    // cite: libcore Matcher.java#find
    fn java_regex_matcher_find_from(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        let [matcher, DexValue::Int(start)] = invocation.arguments.as_slice() else {
            return None;
        };
        let matcher_key = map_identity_key(matcher);
        let (_pattern, input, _search_start) = self.regex_matcher_search_snapshot(&matcher_key)?;
        let Some(search_start) = utf16_units_to_byte_index(&input, *start) else {
            return Some(self.java_regex_index_out_of_bounds("Illegal start index"));
        };

        self.write_regex_matcher_no_match(&matcher_key, search_start)?;

        Some(DexExecutionResult::Int(
            self.java_regex_matcher_search(&matcher_key, search_start)?,
        ))
    }

    // cite: libcore Matcher.java#find
    fn java_regex_matcher_search(&self, matcher_key: &str, search_start: usize) -> Option<i32> {
        let (pattern, input, _search_start) = self.regex_matcher_search_snapshot(matcher_key)?;
        let regex = JavaRegex::new(&pattern)?;
        let captures = regex.captures_at(&input, search_start)?;

        let Some(captures) = captures else {
            self.write_regex_matcher_no_match(matcher_key, search_start)?;

            return Some(0);
        };
        let (start, end) = captures.first().copied().flatten()?;
        let next_search_start = java_regex_next_search_start(&input, start, end);
        let groups = regex_capture_groups(&captures);

        self.write_regex_matcher_match(matcher_key, next_search_start, groups)?;

        Some(1)
    }

    // cite: libcore Matcher.java#matches, lookingAt
    fn java_regex_matcher_anchored(
        &self,
        invocation: &DexInvocation,
        require_end: bool,
    ) -> Option<i32> {
        let matcher_key = regex_matcher_key(invocation)?;
        let (pattern, input, search_start) = self.regex_matcher_search_snapshot(&matcher_key)?;
        let anchored_pattern = if require_end {
            format!(r"\A(?:{pattern})\z")
        } else {
            format!(r"\A(?:{pattern})")
        };
        let regex = JavaRegex::new(&anchored_pattern)?;
        let captures = regex.captures(&input)?;

        let Some(captures) = captures else {
            self.write_regex_matcher_no_match(&matcher_key, search_start)?;

            return Some(0);
        };
        let (start, end) = captures.first().copied().flatten()?;
        let next_search_start = java_regex_next_search_start(&input, start, end);
        let groups = regex_capture_groups(&captures);

        self.write_regex_matcher_match(&matcher_key, next_search_start, groups)?;

        Some(1)
    }

    // cite: libcore Matcher.java#group
    fn java_regex_matcher_group(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        if let [_, DexValue::Int(group_index)] = invocation.arguments.as_slice() {
            if *group_index < 0 {
                return Some(
                    self.java_regex_index_out_of_bounds(&format!("No group {group_index}")),
                );
            }
        }

        let (matcher_key, group_index) = regex_matcher_group_key(invocation)?;
        let (input, groups) = self.java_regex_matcher_groups(&matcher_key)?;
        if groups.is_empty() {
            return Some(self.java_regex_illegal_state("No match found"));
        }
        let Some(range) = groups.get(group_index) else {
            return Some(self.java_regex_index_out_of_bounds(&format!("No group {group_index}")));
        };
        let Some(range) = range else {
            return Some(DexExecutionResult::Value(DexValue::Null));
        };
        let value = input.get(range.start..range.end)?;

        Some(DexExecutionResult::Value(DexValue::String(
            std::rc::Rc::from(value),
        )))
    }

    // cite: libcore Matcher.java#groupCount
    fn java_regex_matcher_group_count(&self, invocation: &DexInvocation) -> Option<i32> {
        let matcher = invocation.arguments.first()?;
        let pattern_object =
            self.read_stored_instance_field(matcher, &java_regex_matcher_pattern_field())?;
        let DexValue::Int(group_count) = self
            .read_stored_instance_field(&pattern_object, &java_regex_pattern_group_count_field())?
        else {
            return None;
        };

        Some(group_count)
    }

    // cite: libcore Matcher.java#start, end
    fn java_regex_matcher_boundary(
        &self,
        invocation: &DexInvocation,
        start_boundary: bool,
    ) -> Option<DexExecutionResult> {
        if let [_, DexValue::Int(group_index)] = invocation.arguments.as_slice() {
            if *group_index < 0 {
                return Some(
                    self.java_regex_index_out_of_bounds(&format!("No group {group_index}")),
                );
            }
        }

        let (matcher_key, group_index) = regex_matcher_group_key(invocation)?;
        let (input, groups) = self.java_regex_matcher_groups(&matcher_key)?;
        if groups.is_empty() {
            return Some(self.java_regex_illegal_state("No match found"));
        }
        let Some(range) = groups.get(group_index) else {
            return Some(self.java_regex_index_out_of_bounds(&format!("No group {group_index}")));
        };
        let Some(range) = range else {
            return Some(DexExecutionResult::Int(-1));
        };
        let byte_index = if start_boundary {
            range.start
        } else {
            range.end
        };

        Some(DexExecutionResult::Int(utf16_units_before_byte(
            &input, byte_index,
        )?))
    }

    // cite: libcore Matcher.java#reset
    fn java_regex_matcher_reset(&self, invocation: &DexInvocation) -> Option<DexValue> {
        let matcher = invocation.arguments.first()?;
        let matcher_key = map_identity_key(matcher);

        match invocation.arguments.as_slice() {
            [_] => {
                self.write_regex_matcher_no_match(&matcher_key, 0)?;
            }
            [_, input] => {
                let text = self.char_sequence_text(input)?;
                let mut runtime = self.runtime.borrow_mut();
                let state = runtime.regex_matchers.get_mut(&matcher_key)?;

                state.input = text;
                state.search_start = 0;
                state.last_groups.clear();
            }
            _ => return None,
        }

        Some(matcher.clone())
    }

    // cite: libcore Matcher.java#replaceAll, replaceFirst, appendReplacement, appendTail, appendExpandedReplacement
    fn java_regex_matcher_replace(
        &self,
        invocation: &DexInvocation,
        first_only: bool,
    ) -> Option<DexExecutionResult> {
        let [matcher, DexValue::String(replacement)] = invocation.arguments.as_slice() else {
            return None;
        };
        let matcher_key = map_identity_key(matcher);
        let (pattern, input, _search_start) = self.regex_matcher_search_snapshot(&matcher_key)?;
        let pattern_object =
            self.read_stored_instance_field(matcher, &java_regex_matcher_pattern_field())?;
        let DexValue::Int(group_count) = self
            .read_stored_instance_field(&pattern_object, &java_regex_pattern_group_count_field())?
        else {
            return None;
        };
        let regex = JavaRegex::new(&pattern)?;
        let mut result = String::new();
        let mut append_position = 0;
        let mut search_start = 0;

        loop {
            let captures = regex.captures_at(&input, search_start)?;
            let Some(captures) = captures else {
                break;
            };
            let (start, end) = captures.first().copied().flatten()?;
            result.push_str(input.get(append_position..start)?);
            let groups = regex_capture_groups(&captures);
            match java_regex_expand_replacement(
                replacement,
                &input,
                &groups,
                usize::try_from(group_count).ok()?,
            ) {
                Ok(expanded) => result.push_str(&expanded),
                Err(JavaRegexReplacementError::IllegalArgument(message)) => {
                    return Some(self.java_regex_illegal_argument(&message));
                }
                Err(JavaRegexReplacementError::Unsupported(construct)) => {
                    self.refuse_java_regex_construct(&construct, replacement);

                    return None;
                }
            }
            append_position = end;
            search_start = java_regex_next_search_start(&input, start, end);
            if first_only || search_start == REGEX_SEARCH_EXHAUSTED {
                break;
            }
        }

        result.push_str(input.get(append_position..)?);
        self.write_regex_matcher_no_match(&matcher_key, search_start)?;

        Some(DexExecutionResult::Value(DexValue::String(
            std::rc::Rc::from(result),
        )))
    }

    fn java_regex_matcher_groups(
        &self,
        matcher_key: &str,
    ) -> Option<(String, Vec<Option<RegexMatchRange>>)> {
        let runtime = self.runtime.borrow();
        let state = runtime.regex_matchers.get(matcher_key)?;

        Some((state.input.clone(), state.last_groups.clone()))
    }

    fn java_regex_illegal_argument(&self, message: &str) -> DexExecutionResult {
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: "Ljava/lang/IllegalArgumentException;".to_owned(),
            detail_message: Some(message.to_owned()),
        }))
    }

    fn java_regex_illegal_state(&self, message: &str) -> DexExecutionResult {
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: "Ljava/lang/IllegalStateException;".to_owned(),
            detail_message: Some(message.to_owned()),
        }))
    }

    fn java_regex_index_out_of_bounds(&self, message: &str) -> DexExecutionResult {
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: "Ljava/lang/IndexOutOfBoundsException;".to_owned(),
            detail_message: Some(message.to_owned()),
        }))
    }

    fn refuse_java_regex_construct(&self, construct: &str, pattern: &str) {
        let primitive = format!("java.util.regex {construct}");
        crate::missing::record(
            &primitive,
            &format!(
                "FIXME: java.util.regex pattern uses {construct}, which the regex engine cannot express\npattern: {pattern}\nnext missing primitive: {primitive}"
            ),
        );
    }
}

// cite: libcore Pattern.java#compile, CASE_INSENSITIVE, COMMENTS, MULTILINE, LITERAL, DOTALL, UNICODE_CASE
fn java_regex_effective_pattern(pattern: &str, flags: i32) -> String {
    if flags & PATTERN_LITERAL != 0 {
        return regex::escape(pattern);
    }

    let translated = translate_java_regex_quoting(pattern);
    let mut inline_flags = String::new();
    if flags & PATTERN_CASE_INSENSITIVE != 0 {
        inline_flags.push('i');
    }
    if flags & PATTERN_COMMENTS != 0 {
        inline_flags.push('x');
    }
    if flags & PATTERN_MULTILINE != 0 {
        inline_flags.push('m');
    }
    if flags & PATTERN_DOTALL != 0 {
        inline_flags.push('s');
    }
    if inline_flags.is_empty() {
        return translated;
    }

    format!("(?{inline_flags}){translated}")
}

// cite: libcore Pattern.java#compile, capturingGroupCount
fn java_regex_capturing_group_count(pattern: &str) -> Option<usize> {
    if let Ok(regex) = regex::Regex::new(pattern) {
        return regex.captures_len().checked_sub(1);
    }

    fancy_regex::Regex::new(pattern)
        .ok()?
        .captures_len()
        .checked_sub(1)
}

// cite: libcore Pattern.java#sum
fn java_regex_unsupported_construct(pattern: &str) -> Option<String> {
    let characters: Vec<char> = pattern.chars().collect();
    let mut index = 0;

    while index < characters.len() {
        match characters[index] {
            '\\' => {
                index += 1;
                let Some(&escaped) = characters.get(index) else {
                    return None;
                };
                index += 1;
                match escaped {
                    'Q' => {
                        while index < characters.len() {
                            if characters[index] == '\\' && characters.get(index + 1) == Some(&'E')
                            {
                                index += 2;
                                break;
                            }
                            index += 1;
                        }
                    }
                    'h' => return Some("\\h horizontal whitespace class".to_owned()),
                    'H' => return Some("\\H non-horizontal-whitespace class".to_owned()),
                    'v' => return Some("\\v vertical whitespace class".to_owned()),
                    'V' => return Some("\\V non-vertical-whitespace class".to_owned()),
                    'G' => return Some("\\G previous-match boundary".to_owned()),
                    'K' => return Some("\\K keep-out boundary".to_owned()),
                    'R' => return Some("\\R linebreak matcher".to_owned()),
                    'X' => return Some("\\X grapheme cluster matcher".to_owned()),
                    'N' => return Some("\\N{name} named character".to_owned()),
                    'c' => return Some("\\cX control escape".to_owned()),
                    '0' => return Some("\\0n octal escape".to_owned()),
                    'p' | 'P' => {
                        if characters.get(index) != Some(&'{') {
                            continue;
                        }
                        index += 1;
                        let name_start = index;
                        while index < characters.len() && characters[index] != '}' {
                            index += 1;
                        }
                        let name: String = characters[name_start..index].iter().collect();
                        if index < characters.len() {
                            index += 1;
                        }
                        if let Some(construct) = java_regex_unsupported_property(&name) {
                            return Some(construct);
                        }
                    }
                    _ => {}
                }
            }
            '(' => {
                index += 1;
                if characters.get(index) != Some(&'?') {
                    continue;
                }
                let mut probe = index + 1;
                let mut flags = String::new();
                while probe < characters.len()
                    && matches!(
                        characters[probe],
                        'i' | 'd' | 'm' | 's' | 'u' | 'x' | 'U' | '-'
                    )
                {
                    flags.push(characters[probe]);
                    probe += 1;
                }
                if flags.is_empty() || !matches!(characters.get(probe), Some(')') | Some(':')) {
                    continue;
                }
                if flags.contains('U') {
                    return Some("(?U) UNICODE_CHARACTER_CLASS flag".to_owned());
                }
                if flags.contains('d') {
                    return Some("(?d) UNIX_LINES flag".to_owned());
                }
            }
            _ => index += 1,
        }
    }

    None
}

// cite: libcore Pattern.java#sum
fn java_regex_unsupported_property(name: &str) -> Option<String> {
    if name.starts_with("In") {
        return Some(format!("\\p{{{name}}} Unicode block class"));
    }
    if name.starts_with("java") {
        return Some(format!("\\p{{{name}}} java.lang.Character class"));
    }
    if regex::Regex::new(&format!(r"\p{{{name}}}")).is_ok()
        || fancy_regex::Regex::new(&format!(r"\p{{{name}}}")).is_ok()
    {
        return None;
    }

    Some(format!("\\p{{{name}}} Unicode property class"))
}

// cite: libcore Pattern.java#compile
fn java_regex_engine_rejection(pattern: &str) -> Option<String> {
    match fancy_regex::Regex::new(pattern) {
        Err(fancy_regex::Error::CompileError(fancy_regex::CompileError::LookBehindNotConst)) => {
            Some("variable-length lookbehind".to_owned())
        }
        _ => None,
    }
}

// cite: libcore Matcher.java#find
fn java_regex_next_search_start(input: &str, match_start: usize, match_end: usize) -> usize {
    if match_start != match_end {
        return match_end;
    }

    match input.get(match_end..).and_then(|tail| tail.chars().next()) {
        Some(character) => match_end + character.len_utf8(),
        None => REGEX_SEARCH_EXHAUSTED,
    }
}

// cite: libcore Pattern.java#split
fn java_regex_split(
    regex: &JavaRegex,
    input: &str,
    limit: i32,
    target_sdk_version: i32,
) -> Option<Vec<String>> {
    let match_limited = limit > 0;
    let mut matches: Vec<String> = Vec::new();
    let mut index = 0;
    let mut search = 0;

    while search <= input.len() {
        let Some((start, end)) = regex.find_at(input, search)? else {
            break;
        };
        if !match_limited || (matches.len() as i32) < limit - 1 {
            let leading_empty_match = index == 0 && start == 0 && end == 0;
            if !(leading_empty_match && target_sdk_version > 28) {
                matches.push(input.get(index..start)?.to_owned());
                index = end;
            }
        } else if matches.len() as i32 == limit - 1 {
            matches.push(input.get(index..)?.to_owned());
            index = end;
        }
        search = match input.get(end..).and_then(|tail| tail.chars().next()) {
            Some(next) if start == end => end + next.len_utf8(),
            None if start == end => input.len() + 1,
            _ => end,
        };
    }

    if index == 0 {
        return Some(vec![input.to_owned()]);
    }
    if !match_limited || (matches.len() as i32) < limit {
        matches.push(input.get(index..)?.to_owned());
    }
    if limit == 0 {
        while matches.last().is_some_and(String::is_empty) {
            matches.pop();
        }
    }

    Some(matches)
}

enum JavaRegexReplacementError {
    IllegalArgument(String),
    Unsupported(String),
}

// cite: libcore Matcher.java#appendExpandedReplacement
fn java_regex_expand_replacement(
    replacement: &str,
    input: &str,
    groups: &[Option<RegexMatchRange>],
    group_count: usize,
) -> std::result::Result<String, JavaRegexReplacementError> {
    let characters: Vec<char> = replacement.chars().collect();
    let mut result = String::new();
    let mut cursor = 0;

    while cursor < characters.len() {
        let current = characters[cursor];
        if current == '\\' {
            cursor += 1;
            let Some(&escaped) = characters.get(cursor) else {
                return Err(JavaRegexReplacementError::IllegalArgument(
                    "character to be escaped is missing".to_owned(),
                ));
            };
            result.push(escaped);
            cursor += 1;
            continue;
        }
        if current != '$' {
            result.push(current);
            cursor += 1;
            continue;
        }

        cursor += 1;
        let Some(&next) = characters.get(cursor) else {
            return Err(JavaRegexReplacementError::IllegalArgument(
                "Illegal group reference: group index is missing".to_owned(),
            ));
        };
        let reference = if next == '{' {
            cursor += 1;
            let mut name = String::new();
            while let Some(&character) = characters.get(cursor) {
                if !character.is_ascii_alphanumeric() {
                    break;
                }
                name.push(character);
                cursor += 1;
            }
            if name.is_empty() {
                return Err(JavaRegexReplacementError::IllegalArgument(
                    "named capturing group has 0 length name".to_owned(),
                ));
            }
            if characters.get(cursor) != Some(&'}') {
                return Err(JavaRegexReplacementError::IllegalArgument(
                    "named capturing group is missing trailing '}'".to_owned(),
                ));
            }
            if name.starts_with(|character: char| character.is_ascii_digit()) {
                return Err(JavaRegexReplacementError::IllegalArgument(format!(
                    "capturing group name {{{name}}} starts with digit character"
                )));
            }

            return Err(JavaRegexReplacementError::Unsupported(format!(
                "${{{name}}} named capturing group reference"
            )));
        } else {
            if !next.is_ascii_digit() {
                return Err(JavaRegexReplacementError::IllegalArgument(
                    "Illegal group reference".to_owned(),
                ));
            }
            let mut reference = next as usize - '0' as usize;
            cursor += 1;
            while let Some(&digit) = characters.get(cursor) {
                if !digit.is_ascii_digit() {
                    break;
                }
                let candidate = reference * 10 + (digit as usize - '0' as usize);
                if group_count < candidate {
                    break;
                }
                reference = candidate;
                cursor += 1;
            }

            reference
        };

        if let Some(Some(range)) = groups.get(reference) {
            result.push_str(input.get(range.start..range.end).unwrap_or(""));
        }
    }

    Ok(result)
}

// cite: libcore Pattern.java#pattern
fn java_regex_pattern_text_field() -> DexFieldId {
    DexFieldId {
        class_descriptor: "Ljava/util/regex/Pattern;".to_owned(),
        type_descriptor: "Ljava/lang/String;".to_owned(),
        name: "pattern".to_owned(),
    }
}

// cite: libcore Pattern.java#flags
fn java_regex_pattern_flags_field() -> DexFieldId {
    DexFieldId {
        class_descriptor: "Ljava/util/regex/Pattern;".to_owned(),
        type_descriptor: "I".to_owned(),
        name: "flags".to_owned(),
    }
}

// cite: libcore Pattern.java#capturingGroupCount
fn java_regex_pattern_group_count_field() -> DexFieldId {
    DexFieldId {
        class_descriptor: "Ljava/util/regex/Pattern;".to_owned(),
        type_descriptor: "I".to_owned(),
        name: "capturingGroupCount".to_owned(),
    }
}

// cite: libcore Matcher.java#parentPattern
fn java_regex_matcher_pattern_field() -> DexFieldId {
    DexFieldId {
        class_descriptor: "Ljava/util/regex/Matcher;".to_owned(),
        type_descriptor: "Ljava/util/regex/Pattern;".to_owned(),
        name: "parentPattern".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dex_interpreter::DexInvokeKind;

    fn invocation(arguments: Vec<DexValue>) -> DexInvocation {
        DexInvocation {
            kind: DexInvokeKind::Virtual,
            range: false,
            method_index: 0,
            argument_registers: Default::default(),
            arguments: arguments.into_iter().collect(),
        }
    }

    fn method(
        class_descriptor: &str,
        name: &str,
        return_type: &str,
        parameters: &[&str],
    ) -> DexMethodId {
        DexMethodId {
            class_descriptor: class_descriptor.to_owned(),
            name: name.to_owned(),
            proto: crate::dex::DexProto {
                shorty: String::new(),
                return_type: return_type.to_owned(),
                parameters: parameters.iter().map(|value| (*value).to_owned()).collect(),
            },
        }
    }

    fn text(value: &str) -> DexValue {
        DexValue::String(std::rc::Rc::from(value))
    }

    fn compile(program: &DexProgram, pattern: &str) -> Option<DexValue> {
        let compile = method(
            "Ljava/util/regex/Pattern;",
            "compile",
            "Ljava/util/regex/Pattern;",
            &["Ljava/lang/String;"],
        );

        match program.invoke_builtin_method(&compile, Some(&invocation(vec![text(pattern)])))? {
            DexExecutionResult::Value(value) => Some(value),
            _ => None,
        }
    }

    fn compile_with_flags(program: &DexProgram, pattern: &str, flags: i32) -> Option<DexValue> {
        let compile = method(
            "Ljava/util/regex/Pattern;",
            "compile",
            "Ljava/util/regex/Pattern;",
            &["Ljava/lang/String;", "I"],
        );

        match program.invoke_builtin_method(
            &compile,
            Some(&invocation(vec![text(pattern), DexValue::Int(flags)])),
        )? {
            DexExecutionResult::Value(value) => Some(value),
            _ => None,
        }
    }

    fn matcher(program: &DexProgram, pattern: &DexValue, input: &str) -> DexValue {
        let matcher = method(
            "Ljava/util/regex/Pattern;",
            "matcher",
            "Ljava/util/regex/Matcher;",
            &["Ljava/lang/CharSequence;"],
        );
        let Some(DexExecutionResult::Value(matcher)) = program.invoke_builtin_method(
            &matcher,
            Some(&invocation(vec![pattern.clone(), text(input)])),
        ) else {
            panic!("Pattern.matcher should return a Matcher");
        };

        matcher
    }

    fn matcher_call(
        program: &DexProgram,
        matcher: &DexValue,
        name: &str,
        return_type: &str,
        parameters: &[&str],
        arguments: Vec<DexValue>,
    ) -> Option<DexExecutionResult> {
        let method = method("Ljava/util/regex/Matcher;", name, return_type, parameters);
        let mut values = vec![matcher.clone()];
        values.extend(arguments);

        program.invoke_builtin_method(&method, Some(&invocation(values)))
    }

    fn pattern_call(
        program: &DexProgram,
        pattern: &DexValue,
        name: &str,
        return_type: &str,
        parameters: &[&str],
        arguments: Vec<DexValue>,
    ) -> Option<DexExecutionResult> {
        let method = method("Ljava/util/regex/Pattern;", name, return_type, parameters);
        let mut values = vec![pattern.clone()];
        values.extend(arguments);

        program.invoke_builtin_method(&method, Some(&invocation(values)))
    }

    // cite: libcore Pattern.java#compile
    // cite: libcore Matcher.java#matches
    #[test]
    fn libcore_pattern_compile_literal_pattern_matches_only_the_literal_text() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "abc").expect("a literal pattern should compile");

        assert_eq!(
            matcher_call(
                &program,
                &matcher(&program, &pattern, "abc"),
                "matches",
                "Z",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher(&program, &pattern, "abd"),
                "matches",
                "Z",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Int(0))
        );
    }

    // cite: libcore Pattern.java#sum
    // cite: libcore Matcher.java#find, group, start, end
    #[test]
    fn libcore_pattern_compile_character_class_matches_members_only() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "[a-c]+").expect("a character class should compile");
        let matcher = matcher(&program, &pattern, "xxbca");

        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher,
                "group",
                "Ljava/lang/String;",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Value(text("bca")))
        );
        assert_eq!(
            matcher_call(&program, &matcher, "start", "I", &[], Vec::new()),
            Some(DexExecutionResult::Int(2))
        );
        assert_eq!(
            matcher_call(&program, &matcher, "end", "I", &[], Vec::new()),
            Some(DexExecutionResult::Int(5))
        );
    }

    // cite: libcore Pattern.java#sum
    // cite: libcore Matcher.java#find, group
    #[test]
    fn libcore_pattern_compile_quantifier_repeats_the_preceding_element() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, r"\d{2,3}").expect("a quantifier should compile");
        let matcher = matcher(&program, &pattern, "a12345");

        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher,
                "group",
                "Ljava/lang/String;",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Value(text("123")))
        );
    }

    // cite: libcore Matcher.java#replaceAll, appendExpandedReplacement
    #[test]
    fn libcore_matcher_replace_all_expands_group_backreference() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, r"(\w+)@(\w+)").expect("a grouped pattern should compile");
        let matcher = matcher(&program, &pattern, "a@b c@d");

        assert_eq!(
            matcher_call(
                &program,
                &matcher,
                "replaceAll",
                "Ljava/lang/String;",
                &["Ljava/lang/String;"],
                vec![text("$2:$1")]
            ),
            Some(DexExecutionResult::Value(text("b:a d:c")))
        );
    }

    // cite: libcore Pattern.java#compile
    #[test]
    fn libcore_pattern_compile_refuses_variable_length_lookbehind_explicitly() {
        let program = DexProgram::new(Vec::new());

        assert_eq!(compile(&program, "(?<=a+)b"), None);
        assert!(
            crate::missing::recorded_entries()
                .iter()
                .any(|entry| entry.primitive == "java.util.regex variable-length lookbehind"),
            "the refusal must name the construct"
        );
    }

    // cite: libcore Pattern.java#sum
    #[test]
    fn libcore_pattern_compile_refuses_horizontal_whitespace_class_explicitly() {
        let program = DexProgram::new(Vec::new());

        assert_eq!(compile(&program, r"\h+"), None);
        assert!(
            crate::missing::recorded_entries()
                .iter()
                .any(|entry| entry.primitive == "java.util.regex \\h horizontal whitespace class"),
            "the refusal must name the construct"
        );
    }

    // cite: libcore Pattern.java#sum
    #[test]
    fn libcore_pattern_compile_refuses_unsupported_unicode_property_explicitly() {
        let program = DexProgram::new(Vec::new());

        assert_eq!(compile(&program, r"\p{Cs}"), None);
        assert!(
            crate::missing::recorded_entries()
                .iter()
                .any(|entry| entry.primitive == "java.util.regex \\p{Cs} Unicode property class"),
            "the refusal must name the construct"
        );
    }

    // cite: libcore Pattern.java#split
    #[test]
    fn libcore_pattern_split_with_limit_keeps_the_remainder_in_the_last_part() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, ",").expect("a literal separator should compile");
        let split = |limit: i32| {
            let Some(DexExecutionResult::Value(parts)) = pattern_call(
                &program,
                &pattern,
                "split",
                "[Ljava/lang/String;",
                &["Ljava/lang/CharSequence;", "I"],
                vec![text("a,b,c"), DexValue::Int(limit)],
            ) else {
                panic!("Pattern.split should return a String[]");
            };
            let length = program
                .array_length(&parts)
                .expect("the array should have a length");
            (0..length)
                .map(|index| program.read_array_value(&parts, index))
                .collect::<Vec<_>>()
        };

        assert_eq!(split(2), vec![Some(text("a")), Some(text("b,c"))]);
        assert_eq!(
            split(0),
            vec![Some(text("a")), Some(text("b")), Some(text("c"))]
        );
        assert_eq!(
            split(-1),
            vec![Some(text("a")), Some(text("b")), Some(text("c"))]
        );
    }

    // cite: libcore Pattern.java#flags, pattern
    // cite: libcore Matcher.java#matches
    #[test]
    fn libcore_pattern_compile_with_flags_carries_pattern_and_flags() {
        let program = DexProgram::new(Vec::new());
        let flags = PATTERN_CASE_INSENSITIVE | PATTERN_DOTALL;
        let pattern = compile_with_flags(&program, "a.b", flags).expect("flagged compile");

        assert_eq!(
            pattern_call(&program, &pattern, "flags", "I", &[], Vec::new()),
            Some(DexExecutionResult::Int(flags))
        );
        assert_eq!(
            pattern_call(
                &program,
                &pattern,
                "pattern",
                "Ljava/lang/String;",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Value(text("a.b")))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher(&program, &pattern, "AxB"),
                "matches",
                "Z",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Int(1))
        );
    }

    // cite: libcore Matcher.java#find
    #[test]
    fn libcore_matcher_find_advances_past_each_non_empty_match() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "a").expect("a literal pattern should compile");
        let matcher = matcher(&program, &pattern, "aa");

        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(0))
        );
    }

    // cite: libcore Matcher.java#group
    #[test]
    fn libcore_matcher_group_returns_null_for_a_group_that_did_not_participate() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "(a)|(b)").expect("an alternation should compile");
        let matcher = matcher(&program, &pattern, "b");

        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher,
                "group",
                "Ljava/lang/String;",
                &["I"],
                vec![DexValue::Int(1)]
            ),
            Some(DexExecutionResult::Value(DexValue::Null))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher,
                "group",
                "Ljava/lang/String;",
                &["I"],
                vec![DexValue::Int(2)]
            ),
            Some(DexExecutionResult::Value(text("b")))
        );
    }

    // cite: libcore Matcher.java#lookingAt
    #[test]
    fn libcore_matcher_looking_at_matches_a_prefix_only() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "ab").expect("a literal pattern should compile");
        let prefix = matcher(&program, &pattern, "abc");

        assert_eq!(
            matcher_call(&program, &prefix, "lookingAt", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(&program, &prefix, "end", "I", &[], Vec::new()),
            Some(DexExecutionResult::Int(2))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher(&program, &pattern, "xab"),
                "lookingAt",
                "Z",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Int(0))
        );
    }

    // cite: libcore Matcher.java#groupCount
    #[test]
    fn libcore_matcher_group_count_counts_capturing_groups() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "(a)(?:b)(c)").expect("a grouped pattern should compile");

        assert_eq!(
            matcher_call(
                &program,
                &matcher(&program, &pattern, "abc"),
                "groupCount",
                "I",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Int(2))
        );
    }

    // cite: libcore Matcher.java#reset
    #[test]
    fn libcore_matcher_reset_restarts_the_search_from_the_beginning() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "a").expect("a literal pattern should compile");
        let matcher = matcher(&program, &pattern, "aa");

        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(
                &program,
                &matcher,
                "reset",
                "Ljava/util/regex/Matcher;",
                &[],
                Vec::new()
            ),
            Some(DexExecutionResult::Value(matcher.clone()))
        );
        assert_eq!(
            matcher_call(&program, &matcher, "find", "Z", &[], Vec::new()),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            matcher_call(&program, &matcher, "start", "I", &[], Vec::new()),
            Some(DexExecutionResult::Int(0))
        );
    }

    // cite: libcore Matcher.java#replaceFirst
    #[test]
    fn libcore_matcher_replace_first_replaces_only_the_first_match() {
        let program = DexProgram::new(Vec::new());
        let pattern = compile(&program, "a").expect("a literal pattern should compile");
        let matcher = matcher(&program, &pattern, "aaa");

        assert_eq!(
            matcher_call(
                &program,
                &matcher,
                "replaceFirst",
                "Ljava/lang/String;",
                &["Ljava/lang/String;"],
                vec![text("b")]
            ),
            Some(DexExecutionResult::Value(text("baa")))
        );
    }
}
