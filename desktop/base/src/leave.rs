use futures_util::future::LocalBoxFuture;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaveReason {
    /// Another object opens in the main area.
    OpenOther,
    SwitchVault,
    Quit,
}

type Hook = Rc<dyn Fn(LeaveReason) -> LocalBoxFuture<'static, Result<(), String>>>;

/// Work that must be done before what is open goes away: the editor saves,
/// the canvas sends its last edits.
#[derive(Clone, Default)]
pub struct LeaveHooks(Rc<RefCell<Vec<(&'static str, Hook)>>>);

impl LeaveHooks {
    /// `name` appears in the message when the hook fails: "could not save
    /// the page: ...". The hook of a component that is hidden or empty
    /// answers `Ok` at once. `Err` with an empty text stops the leaving without
    /// a message: the hook asked the person, and they chose to stay.
    ///
    /// The hooks run in the order the areas are launched (`desktop/app`): the
    /// editor and the viewers have saved when the vaults area commits.
    pub fn add<F>(&self, name: &'static str, hook: impl Fn(LeaveReason) -> F + 'static)
    where
        F: Future<Output = Result<(), String>> + 'static,
    {
        self.0.borrow_mut().push((name, Rc::new(move |reason| Box::pin(hook(reason)))));
    }

    /// Run every hook, one after the other, and answer what failed, or an
    /// empty text when somebody only chose to stay. Later hooks run even when
    /// one fails.
    pub async fn run(&self, reason: LeaveReason) -> Result<(), String> {
        let hooks = self.0.borrow().clone();
        let (mut failed, mut stay) = (Vec::new(), false);
        for (name, hook) in hooks {
            match hook(reason).await {
                Ok(()) => {}
                Err(e) if e.is_empty() => stay = true,
                Err(e) => failed.push(format!("{name}: {e}")),
            }
        }
        if failed.is_empty() && !stay { Ok(()) } else { Err(failed.join("\n")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn every_hook_runs_and_a_choice_to_stay_is_silent() {
        let run = |answers: &'static [&'static str]| {
            let (hooks, ran) = (LeaveHooks::default(), Rc::new(Cell::new(0)));
            for answer in answers {
                let ran = ran.clone();
                hooks.add("save", move |_| {
                    ran.set(ran.get() + 1);
                    std::future::ready(if *answer == "ok" { Ok(()) } else { Err((*answer).to_owned()) })
                });
            }
            let result = gtk::glib::MainContext::new().block_on(hooks.run(LeaveReason::Quit));
            assert_eq!(ran.get(), answers.len());
            result
        };
        assert_eq!(run(&["ok", "ok"]), Ok(()));
        assert_eq!(run(&["", "ok"]), Err(String::new()));
        assert_eq!(run(&["disk full", "", "ok"]), Err("save: disk full".into()));
    }
}
