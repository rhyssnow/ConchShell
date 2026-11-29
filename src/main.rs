#![allow(non_camel_case_types)]
#![allow(non_snake_case)]

mod execution;
mod buildSteps;

use std::env;
use std::fs::{exists, File};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use colored::Colorize;
use hostname::get;
use rustyline::{Cmd, DefaultEditor, KeyCode, KeyEvent, Modifiers};
use rustyline::error::ReadlineError;
use crate::execution::{run};

fn main () {
    let mut rl = DefaultEditor::new().unwrap();
    let user = env::var("USER").unwrap();
    let shellPgid = unsafe { libc::getpgrp() };
    unsafe {
        libc::signal(libc::SIGTTOU, libc::SIG_IGN);
    }
    if !exists(env::home_dir().unwrap().to_str().unwrap().to_string() + "/.conch_history").unwrap() {
        File::create(env::home_dir().unwrap().to_str().unwrap().to_string() + "/.conch_history").unwrap();
    }

    rl.bind_sequence(KeyEvent(KeyCode::Up, Modifiers::NONE), Cmd::PreviousHistory);
    rl.bind_sequence(KeyEvent(KeyCode::Down, Modifiers::NONE), Cmd::NextHistory);

    let historyPath = env::home_dir().unwrap().join(".conch_history");

    rl.load_history(&historyPath).unwrap();

    let term = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGHUP, signal_hook::consts::SIGTERM, signal_hook::consts::SIGQUIT] {
        signal_hook::flag::register(sig, Arc::clone(&term)).unwrap();
    }

    while !term.load(Ordering::Relaxed) {
        println!("{}{}{} {} ",
                 user.clone().purple().bold(),
                 "@".bold(),
                 get().unwrap().to_str().unwrap().red().bold(),
                 match env::current_dir().unwrap().file_name() {
                     Some(dir) => {
                         dir.to_str().unwrap().blue()
                     }
                     None => {
                         "/".blue()
                     }
                 }
        );

        let input = rl.readline("   > ");
        match input {
            Ok(mut input) => {
                input = input.trim().to_string();
                rl.add_history_entry(&input).unwrap();
                run(input);

                unsafe {
                    libc::tcsetpgrp(libc::STDIN_FILENO, shellPgid);
                }
            }
            Err(ReadlineError::Interrupted) => {
                continue
            }
            Err(ReadlineError::Eof) => {
                break
            }
            Err(_) => {
                print!("Error reading input");
            }
        }
    }
    rl.save_history(&historyPath).unwrap();}