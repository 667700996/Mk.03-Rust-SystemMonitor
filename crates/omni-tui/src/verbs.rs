//! `omni check day.omni` instead of `omni --check day.omni`.
//!
//! Everything omni does has a flag, and a verb is a shorter way to write one: `omni compare new.omni old.omni` becomes
//! `omni --replay=new.omni --against=old.omni` before anything reads the line. So a verb can do nothing that a flag
//! cannot, and whatever was written with flags means what it always meant. [`VERBS`] is all there is to know about them:
//! the list in `omni --help` and the page that `omni help VERB` prints are both made from it, with the words that the
//! flags have for themselves.

use crate::cli::Cli;
use clap::{Arg, CommandFactory};
use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;

/// How wide the pages are.
const WIDE: usize = 96;

/// What follows if the last word can be given several times.
const MORE: &str = " …";

/// A shorter way to write some flags.
#[derive(Clone, Copy, Debug)]
pub struct Verb {
    /// The word itself.
    pub name: &'static str,
    /// What it takes, in this order, and the flag that each of them goes to. A flag without a name for what it takes
    /// takes nothing.
    pub takes: &'static [(&'static str, &'static str)],
    /// What may follow: more of the last of these, or a command.
    pub then: &'static str,
    /// What it is for, in a few words.
    pub about: &'static str,
    /// The flags that go well with it.
    pub with: &'static [&'static str],
    /// Lines to copy, each with what it does.
    pub examples: &'static [(&'static str, &'static str)],
}

/// Every verb there is, those that look at a machine first.
pub const VERBS: [Verb; 20] = [
    Verb {
        name: "demo",
        takes: &[("", "demo")],
        then: "",
        about: "a fictional workstation, the same every time",
        with: &["seed", "overlook", "theme", "law", "record"],
        examples: &[("omni demo", "look around"), ("omni demo --seed 7 -t ember", "another one, in other colours")],
    },
    Verb {
        name: "overlook",
        takes: &[("", "overlook")],
        then: "",
        about: "the past as land, a turn of the machine's rhythm to a row",
        with: &["demo", "replay", "law", "theme", "still", "cells"],
        examples: &[
            ("omni overlook --demo", "the land of the fictional workstation"),
            ("omni overlook --replay day.omni -l 'cpu < 80'", "a day, in which s raises the sea to 80 %"),
        ],
    },
    Verb {
        name: "beats",
        takes: &[("", "beats")],
        then: "",
        about: "the hidden clocks of the machine, and when they strike next",
        with: &["demo", "replay", "theme", "still", "cells"],
        examples: &[
            ("omni beats --demo", "the clocks of the fictional workstation"),
            ("omni beats", "those of this machine, as they are found"),
        ],
    },
    Verb {
        name: "watch",
        takes: &[("[NAME=]TARGET", "machine")],
        then: MORE,
        about: "several machines on one time axis, over ssh",
        with: &["law", "laws", "interval", "theme"],
        examples: &[
            ("omni watch web1 db=me@10.0.0.7 .", "two others and this one"),
            ("omni watch a=demo:1 b=demo:2+4", "two fictional ones"),
        ],
    },
    Verb {
        name: "try",
        takes: &[("NAME|PID", "try")],
        then: "",
        about: "what does a program cause? pause it at random and see",
        with: &["interval", "record"],
        examples: &[("omni try postgres", "asks first, and lets go of it in the end")],
    },
    Verb {
        name: "lull",
        takes: &[("TAKES", "lull"), ("WITHIN", "within")],
        then: " -- COMMAND",
        about: "do a job while the machine has little else to do",
        with: &["whole", "learn", "record"],
        examples: &[("omni lull 20m 2h -- make release", "twenty minutes of work, done in two hours at the latest")],
    },
    Verb {
        name: "replay",
        takes: &[("FILE", "replay")],
        then: "",
        about: "play a recording back",
        with: &["speed", "at", "law", "laws", "without", "overlook", "theme"],
        examples: &[
            ("omni replay day.omni --speed 4", "four times as fast"),
            ("omni replay day.omni --at 14:30", "from half past two on, with the past before it"),
        ],
    },
    Verb {
        name: "compare",
        takes: &[("NEW", "replay"), ("OLD", "against")],
        then: "",
        about: "play a recording back over an earlier one",
        with: &["speed", "law", "theme"],
        examples: &[("omni compare new.omni old.omni", "what is different this time?")],
    },
    Verb {
        name: "inspect",
        takes: &[("FILE", "inspect")],
        then: "",
        about: "a recording in numbers",
        with: &[],
        examples: &[("omni inspect day.omni", "how long, how busy, how large")],
    },
    Verb {
        name: "contents",
        takes: &[("FILE", "contents")],
        then: "",
        about: "a recording as a list of chapters",
        with: &[],
        examples: &[("omni contents day.omni", "what was the machine doing, and when?")],
    },
    Verb {
        name: "atlas",
        takes: &[("FILE", "atlas")],
        then: "",
        about: "which programs of a recording move together",
        with: &[],
        examples: &[("omni atlas day.omni", "who works with whom?")],
    },
    Verb {
        name: "hear",
        takes: &[("FILE", "hear")],
        then: "",
        about: "what comes back at regular times in a recording",
        with: &[],
        examples: &[("omni hear day.omni", "who has a clock, and when does it strike next?")],
    },
    Verb {
        name: "check",
        takes: &[("FILE", "check")],
        then: "",
        about: "did a recording keep these laws? status 0 or 1",
        with: &["law", "laws", "without"],
        examples: &[
            ("omni check day.omni -l 'mem < 85'", "was it kept?"),
            ("omni check day.omni -l 'mem < 85' --without chrome", "and would it have been without that?"),
            ("omni check new.omni --laws laws.txt", "every law of a file"),
        ],
    },
    Verb {
        name: "mine",
        takes: &[("FILE", "mine")],
        then: "",
        about: "the laws a recording has kept, though nobody wrote them",
        with: &["law"],
        examples: &[
            ("omni mine good.omni > laws.txt", "for check to read"),
            ("omni mine good.omni -l 'cpu > 80 -> cpu < 50 within ?'", "how long did that take at most?"),
        ],
    },
    Verb {
        name: "excerpt",
        takes: &[("FILE", "excerpt")],
        then: "",
        about: "the shortest stretch of a recording that breaks a law",
        with: &["law", "record"],
        examples: &[(
            "omni excerpt bad.omni -l 'cpu < 90' -r proof.omni",
            "the few samples that show it, and nothing else",
        )],
    },
    Verb {
        name: "imagine",
        takes: &[("LAW", "imagine")],
        then: "",
        about: "a small story that would break a law",
        with: &["record"],
        examples: &[("omni imagine 'cpu > 80 -> cpu < 50 within 1m'", "what would it take?")],
    },
    Verb {
        name: "backtest",
        takes: &[("FILE", "backtest")],
        then: "",
        about: "how good would the forecasts have been?",
        with: &[],
        examples: &[("omni backtest day.omni", "next to simpler ones")],
    },
    Verb {
        name: "rehearse",
        takes: &[("FILE", "rehearse"), ("TAKES", "lull"), ("WITHIN", "within")],
        then: "",
        about: "what would have come of a lull on a recording",
        with: &["whole"],
        examples: &[("omni rehearse day.omni 20m 2h", "when would it have run, and how much in the way?")],
    },
    Verb {
        name: "repack",
        takes: &[("OLD", "repack"), ("NEW", "record")],
        then: "",
        about: "the same recording in the newest and smallest format",
        with: &[],
        examples: &[("omni repack old.omni new.omni", "every sample as it was, many times smaller")],
    },
    Verb {
        name: "picture",
        takes: &[("OUT.svg", "export-svg")],
        then: "",
        about: "one frame as an SVG file, without a terminal",
        with: &["demo", "replay", "frames", "rewind", "ahead", "size", "theme", "overlook", "law"],
        examples: &[("omni picture land.svg --demo --overlook --frames 1500", "the land after 25 minutes")],
    },
];

/// What a command line turns out to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// The same in flags.
    Flags(Vec<OsString>),
    /// Somebody wants to know more, and this is the answer.
    Page(String),
}

impl Verb {
    /// What it looks like: `check FILE`.
    fn shape(&self) -> String {
        let named = self.takes.iter().map(|(what, _)| *what).filter(|what| !what.is_empty());
        named.fold(self.name.to_owned(), |all, what| all + " " + what) + self.then
    }

    /// The flags that stand for it with these words.
    fn flags(&self, words: Vec<OsString>) -> Result<Vec<OsString>, String> {
        let wanted = self.takes.iter().filter(|(what, _)| !what.is_empty()).count();
        if words.len() < wanted || (words.len() > wanted && self.then != MORE) {
            let given = match words.len() {
                0 => "nothing".to_owned(),
                _ => words.iter().map(|word| word.to_string_lossy()).collect::<Vec<_>>().join(" "),
            };
            return Err(format!("it is omni {}, and not {given}\n\nomni help {} says more", self.shape(), self.name));
        }
        let own = |i: usize| self.takes[i.min(self.takes.len() - 1)].1;
        if wanted == 0 {
            return Ok(vec![format!("--{}", own(0)).into()]);
        }
        // In one piece, or a file called -x would be a flag.
        let joined = words.into_iter().enumerate().map(|(i, word)| {
            let mut flag = OsString::from(format!("--{}=", own(i)));
            flag.push(word);
            flag
        });
        Ok(joined.collect())
    }

    /// All there is to say about it.
    fn page(&self) -> String {
        let cli = Cli::command();
        let find = |long: &str| cli.get_arguments().find(|arg| arg.get_long() == Some(long));
        let help = |arg: &Arg| arg.get_long_help().or(arg.get_help()).map_or(String::new(), ToString::to_string);
        let shape = if self.with.is_empty() {
            self.shape()
        } else {
            self.shape().replacen(self.name, &format!("{} [OPTIONS]", self.name), 1)
        };
        let mut page = format!("{}\n\nUsage: omni {shape}\n", self.about);
        page += "\nStands for:\n";
        for (what, flag) in self.takes {
            let words = find(flag).map_or(String::new(), help);
            entry(&mut page, format!("--{flag} {what}").trim_end(), &words);
        }
        if !self.with.is_empty() {
            page += "\nGoes with:\n";
        }
        for arg in self.with.iter().filter_map(|long| find(long)) {
            let short = arg.get_short().map_or(String::new(), |c| format!("-{c}, "));
            let value = arg.get_value_names().filter(|_| arg.get_action().takes_values());
            let value = value.and_then(|names| names.first()).map_or(String::new(), |name| format!(" <{name}>"));
            entry(&mut page, &format!("{short}--{}{value}", arg.get_long().unwrap_or_default()), &help(arg));
        }
        page += "\nFor example:\n";
        for (line, what) in self.examples {
            _ = writeln!(page, "  {line}\n      {what}");
        }
        page + "\nEvery flag there is: omni --help\n"
    }
}

/// Adds a heading and, set in from it, a text of any length.
fn entry(page: &mut String, heading: &str, text: &str) {
    _ = write!(page, "  {heading}");
    let mut column = WIDE;
    for word in text.split_whitespace() {
        let wide = word.chars().count() + 1;
        if column + wide > WIDE {
            page.push_str("\n     ");
            column = 5;
        }
        page.push(' ');
        page.push_str(word);
        column += wide;
    }
    page.push('\n');
}

/// The list of them for `omni --help`.
#[must_use]
pub fn list() -> String {
    let wide = VERBS.iter().map(|verb| verb.shape().chars().count()).max().unwrap_or(0);
    let mut list = "Verbs, which are shorter than flags; omni help VERB says more:\n".to_owned();
    for verb in &VERBS {
        _ = writeln!(list, "  {:wide$}  {}", verb.shape(), verb.about);
    }
    list
}

/// How many letters have to be put in, left out or exchanged to make one word of another.
fn typos(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.chars().count()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.chars().enumerate() {
            let best = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], best);
        }
    }
    row[b.chars().count()]
}

fn find(name: &str) -> Result<&'static Verb, String> {
    if let Some(verb) = VERBS.iter().find(|verb| verb.name == name) {
        return Ok(verb);
    }
    let close = VERBS.iter().map(|verb| (typos(name, verb.name), verb.name)).min().filter(|(typos, _)| *typos < 3);
    let hint = close.map_or(String::new(), |(_, verb)| format!(", but there is '{verb}'"));
    Err(format!("there is no '{name}'{hint}\n\nomni help lists all there is"))
}

/// Whether the word after this one belongs to it.
fn takes_the_next(arg: &OsStr, flags: &[Arg]) -> bool {
    let Some(text) = arg.to_str() else { return false };
    let takes = |flag: Option<&Arg>| flag.is_some_and(|flag| flag.get_action().takes_values());
    if let Some(long) = text.strip_prefix("--") {
        return takes(flags.iter().find(|flag| flag.get_long() == Some(long)));
    }
    // What a letter takes may follow it at once: then it is not the last one.
    let mut letters = text.chars().skip(1);
    let first = letters.find(|c| takes(flags.iter().find(|flag| flag.get_short() == Some(*c))));
    first.is_some() && letters.next().is_none()
}

/// Reads a command line, with the name of the program at its start.
///
/// # Errors
///
/// If it begins with a word that is no verb, or with one that gets too little or too much.
pub fn read(line: Vec<OsString>) -> Result<Line, String> {
    let first = line.get(1).and_then(|word| word.to_str()).unwrap_or("-");
    if first.starts_with('-') || first.is_empty() {
        return Ok(Line::Flags(line));
    }
    let mut rest = line.iter().skip(2);
    if first == "help" {
        return match rest.next() {
            None => Ok(Line::Flags(vec![line[0].clone(), "--help".into()])),
            Some(word) => {
                let verb = find(&word.to_string_lossy())?;
                let more = rest.next().map(|word| word.to_string_lossy());
                more.map_or(Ok(Line::Page(verb.page())), |more| {
                    Err(format!("omni help takes one verb: what is '{more}'?"))
                })
            }
        };
    }
    let verb = find(first)?;
    let known: Vec<Arg> = Cli::command().get_arguments().cloned().collect();
    let (mut words, mut flags) = (Vec::new(), Vec::new());
    while let Some(arg) = rest.next() {
        if arg == "--help" || arg == "-h" {
            return Ok(Line::Page(verb.page()));
        }
        if arg == "--" {
            // What follows is a command of its own.
            flags.push(arg.clone());
            flags.extend(rest.by_ref().cloned());
        } else if arg.to_string_lossy().starts_with('-') && arg.len() > 1 {
            flags.push(arg.clone());
            if takes_the_next(arg, &known) {
                flags.extend(rest.next().cloned());
            }
        } else {
            words.push(arg.clone());
        }
    }
    let own = verb.flags(words)?;
    Ok(Line::Flags(std::iter::once(line[0].clone()).chain(own).chain(flags).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use proptest::prelude::*;

    /// Takes a line apart as a shell does, as far as the examples need it.
    fn shell(line: &str) -> Vec<OsString> {
        let (mut words, mut quoted, mut apart) = (Vec::<String>::new(), false, true);
        for c in line.chars() {
            match c {
                '\'' => quoted = !quoted,
                // Where the output goes is the shell's business.
                '>' if !quoted => break,
                ' ' if !quoted => apart = true,
                _ if std::mem::take(&mut apart) => words.push(c.into()),
                _ => words.last_mut().unwrap().push(c),
            }
        }
        words.into_iter().map(OsString::from).collect()
    }

    fn flags(line: &str) -> Vec<OsString> {
        match read(shell(line)) {
            Ok(Line::Flags(flags)) => flags,
            other => panic!("{line}: {other:?}"),
        }
    }

    fn meant(line: &str) -> String {
        format!("{:?}", Cli::try_parse_from(flags(line)).unwrap_or_else(|e| panic!("{line}: {e}")))
    }

    #[test]
    fn a_verb_means_what_its_flags_mean() {
        for (verb, plain) in [
            ("omni check a.omni -l 'cpu < 9'", "omni --check a.omni -l 'cpu < 9'"),
            ("omni check -l 'cpu < 9' a.omni", "omni --check a.omni -l 'cpu < 9'"),
            ("omni check --law='cpu < 9' a.omni", "omni --check a.omni -l 'cpu < 9'"),
            ("omni check -l'cpu < 9' a.omni", "omni --check a.omni -l 'cpu < 9'"),
            ("omni compare -t ember new.omni old.omni", "omni --replay new.omni --against old.omni -t ember"),
            ("omni repack old.omni new.omni", "omni --repack old.omni -r new.omni"),
            ("omni overlook --demo --seed 7", "omni --demo --overlook --seed 7"),
            ("omni watch a=demo:1 -i 500 b=demo:2", "omni -m a=demo:1 -m b=demo:2 -i 500"),
            ("omni lull 20m 2h -- make -j 4 release", "omni --lull 20m --within 2h -- make -j 4 release"),
            ("omni rehearse a.omni 20m 2h --whole", "omni --rehearse a.omni --lull 20m --within 2h --whole"),
            ("omni imagine 'cpu > 80 -> cpu < 50 within 1m'", "omni --imagine 'cpu > 80 -> cpu < 50 within 1m'"),
        ] {
            assert_eq!(meant(verb), meant(plain), "{verb}");
        }
        // A line of flags is not touched, whatever is in it.
        let old = shell("omni --check help -l check");
        assert_eq!(read(old.clone()), Ok(Line::Flags(old)));
        assert_eq!(read(vec!["omni".into()]), Ok(Line::Flags(vec!["omni".into()])));
        // A file may have the name of a verb, or look like a flag once it has a flag of its own.
        assert!(meant("omni replay replay").contains("replay: Some(\"replay\")"));
        assert_eq!(flags("omni inspect ./-x")[1], "--inspect=./-x");
    }

    #[test]
    fn every_verb_can_be_used_as_its_page_says() {
        let cli = Cli::command();
        let find = |long: &str| cli.get_arguments().find(|arg| arg.get_long() == Some(long));
        for (i, verb) in VERBS.iter().enumerate() {
            assert!(VERBS[..i].iter().all(|other| other.name != verb.name) && verb.name != "help");
            for (line, _) in verb.examples {
                assert!(line.starts_with(&format!("omni {} ", verb.name)) || *line == format!("omni {}", verb.name));
                meant(line);
            }
            let Ok(Line::Page(page)) = read(shell(&format!("omni help {}", verb.name))) else { panic!() };
            assert_eq!(read(shell(&format!("omni {} --help", verb.name))), Ok(Line::Page(page.clone())));
            let words = verb.shape().split_off(verb.name.len());
            assert!(page.contains(&format!("Usage: omni {}", verb.name)), "{page}");
            assert!(page.lines().nth(2).unwrap().ends_with(&words) && page.contains(verb.about), "{page}");
            assert!(page.lines().all(|line| line.chars().count() <= WIDE), "{page}");
            let own: Vec<&Arg> = verb.takes.iter().map(|(_, flag)| find(flag).unwrap()).collect();
            for (arg, (what, _)) in own.iter().zip(verb.takes) {
                assert_eq!(arg.get_action().takes_values(), !what.is_empty(), "{}", verb.name);
            }
            for with in verb.with {
                let with = find(with).unwrap_or_else(|| panic!("{} goes with {with}, which there is not", verb.name));
                assert!(page.contains(&format!("--{}", with.get_long().unwrap())), "{page}");
                for own in &own {
                    let against =
                        |a: &Arg, b: &Arg| cli.get_arg_conflicts_with(a).iter().any(|c| c.get_id() == b.get_id());
                    assert!(!against(own, with) && !against(with, own), "{}: {own} with {with}", verb.name);
                }
            }
        }
        let list = list();
        assert!(VERBS.iter().all(|verb| list.contains(&verb.shape())), "{list}");
    }

    #[test]
    fn whoever_gets_a_verb_wrong_is_told_what_is_right() {
        let wrong = |line: &str| read(shell(line)).unwrap_err();
        assert!(wrong("omni chek a.omni").starts_with("there is no 'chek', but there is 'check'"));
        assert!(wrong("omni help insepct").starts_with("there is no 'insepct', but there is 'inspect'"));
        assert!(wrong("omni day.omni").starts_with("there is no 'day.omni'\n"));
        assert!(wrong("omni check").starts_with("it is omni check FILE, and not nothing"));
        assert!(wrong("omni compare a b c").starts_with("it is omni compare NEW OLD, and not a b c"));
        assert!(wrong("omni demo now").starts_with("it is omni demo, and not now"));
        assert!(wrong("omni help check day.omni").starts_with("omni help takes one verb"));
        assert!(wrong("omni lull 20m").starts_with("it is omni lull TAKES WITHIN -- COMMAND, and not 20m"));
        assert!(wrong("omni watch").starts_with("it is omni watch [NAME=]TARGET …, and not nothing"));
    }

    proptest! {
        /// Wherever the flags stand, before, between or after the words, the line means the same.
        #[test]
        fn words_and_flags_mix_in_any_order(order in Just(vec![0, 1, 2, 3, 4]).prop_shuffle()) {
            let parts: [&[&str]; 5] = [&["new.omni"], &["old.omni"], &["-t", "paper"], &["--speed=2"], &["--law", "cpu < 9"]];
            // The words keep their own order: it says which is which.
            let place = |part| order.iter().position(|p| *p == part).unwrap();
            prop_assume!(place(0) < place(1));
            let args = ["omni", "compare"].iter().chain(order.iter().flat_map(|i| parts[*i]));
            let Ok(Line::Flags(line)) = read(args.map(OsString::from).collect()) else { panic!() };
            let cli = Cli::try_parse_from(line).unwrap();
            prop_assert_eq!(cli.replay, Some("new.omni".into()));
            prop_assert_eq!(cli.against, Some("old.omni".into()));
            prop_assert_eq!((cli.theme.as_str(), cli.speed, cli.law.len()), ("paper", 2.0, 1));
        }

        /// The number of typos is a distance, and one typo is one.
        #[test]
        fn typos_are_counted(a in "[a-d]{0,6}", b in "[a-d]{0,6}", c in "[a-d]{0,6}", at in 0usize..7) {
            prop_assert_eq!(typos(&a, &b), typos(&b, &a));
            prop_assert_eq!(typos(&a, &b) == 0, a == b);
            prop_assert!(typos(&a, &c) <= typos(&a, &b) + typos(&b, &c));
            let (head, tail) = a.split_at(at.min(a.len()));
            prop_assert_eq!(typos(&a, &format!("{head}x{tail}")), 1);
        }
    }
}
