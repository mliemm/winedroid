use super::*;

fn monitor_key(object: &DexValue) -> Option<String> {
    match object {
        DexValue::Object(_) | DexValue::Reference(_) | DexValue::String(_) => {
            Some(map_identity_key(object))
        }
        _ => None,
    }
}

impl DexProgram {
    pub(super) fn monitor_enter(&self, object: &DexValue) -> Result<()> {
        // cite: art interpreter_switch_impl-inl.h#MONITOR_ENTER
        // cite: art monitor.cc#MonitorEnter
        let Some(key) = monitor_key(object) else {
            return Ok(());
        };
        let thread = map_identity_key(&self.runtime.borrow().current_guest_thread);
        let owner = self
            .runtime
            .borrow()
            .monitors
            .get(&key)
            .and_then(|holders| {
                holders
                    .iter()
                    .find(|(holder, _)| *holder != thread)
                    .map(|(holder, _)| holder.clone())
            });
        if let Some(owner) = owner {
            if self.is_attached_peer(&thread) || self.is_attached_peer(&owner) {
                return Err(WinedroidError::new(format!(
                    "next missing primitive: monitor-enter that blocks on a monitor another guest thread holds\nmonitor: {object}\nowner: {owner}\nthread: {thread}"
                )));
            }
        }
        self.monitor_reacquire(&key, thread, 1);
        Ok(())
    }

    pub(super) fn monitor_exit(&self, object: &DexValue) {
        // cite: art interpreter_switch_impl-inl.h#MONITOR_EXIT
        // cite: art monitor.cc#MonitorExit
        self.monitor_release(object, 1);
    }

    pub(super) fn monitor_release(&self, object: &DexValue, limit: u32) -> u32 {
        let Some(key) = monitor_key(object) else {
            return 0;
        };
        let thread = map_identity_key(&self.runtime.borrow().current_guest_thread);
        let mut runtime = self.runtime.borrow_mut();
        let Some(holders) = runtime.monitors.get_mut(&key) else {
            return 0;
        };
        let Some(position) = holders.iter().position(|(holder, _)| *holder == thread) else {
            return 0;
        };
        let released = holders[position].1.min(limit);
        holders[position].1 -= released;
        if holders[position].1 == 0 {
            holders.swap_remove(position);
        }
        if holders.is_empty() {
            runtime.monitors.remove(&key);
        }
        released
    }

    pub(super) fn monitor_restore(&self, object: &DexValue, count: u32) {
        let Some(key) = monitor_key(object) else {
            return;
        };
        if count == 0 {
            return;
        }
        let thread = map_identity_key(&self.runtime.borrow().current_guest_thread);
        self.monitor_reacquire(&key, thread, count);
    }

    fn monitor_reacquire(&self, key: &str, thread: String, count: u32) {
        let mut runtime = self.runtime.borrow_mut();
        let holders = runtime.monitors.entry(key.to_owned()).or_default();
        match holders.iter_mut().find(|(holder, _)| *holder == thread) {
            Some((_, held)) => *held += count,
            None => holders.push((thread, count)),
        }
    }

    #[cfg(test)]
    pub(super) fn monitor_holds(&self, object: &DexValue) -> u32 {
        let Some(key) = monitor_key(object) else {
            return 0;
        };
        let thread = map_identity_key(&self.runtime.borrow().current_guest_thread);
        self.runtime
            .borrow()
            .monitors
            .get(&key)
            .and_then(|holders| holders.iter().find(|(holder, _)| *holder == thread))
            .map_or(0, |(_, held)| *held)
    }
}
