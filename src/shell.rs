use std::env::set_current_dir;
use std::fs::{exists, File, OpenOptions};
use std::process::{Child, Stdio};
use std::{env, thread};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use colored::Colorize;
use hostname::get;
use rustyline::{Cmd, DefaultEditor, KeyCode, KeyEvent, Modifiers};
use rustyline::error::ReadlineError;
use crate::buildSteps::{buildCommand, parse};

pub fn subShell (mut input: String) -> Stdio {
    if input.is_empty() {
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
        rl.save_history(&historyPath).unwrap();
        Stdio::null()
    }
    else {
        let mut rl = DefaultEditor::new().unwrap();
        let user = env::var("USER").unwrap();
        let shellPgid = unsafe { libc::getpgrp() };
        unsafe {
            libc::signal(libc::SIGTTOU, libc::SIG_IGN);
        }
        if !exists(env::home_dir().unwrap().to_str().unwrap().to_string() + "/.conch_history").unwrap() {
            File::create(env::home_dir().unwrap().to_str().unwrap().to_string() + "/.conch_history").unwrap();
        }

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

            input = input.trim().to_string();
            rl.add_history_entry(&input).unwrap();
            run(input);

            unsafe {
                libc::tcsetpgrp(libc::STDIN_FILENO, shellPgid);
            }
            break
        }
        rl.save_history(&historyPath).unwrap();
        Stdio::null()
    }
}

pub(crate) fn run (input: String) {

    let processes = parse(input);

    let mut prevPiped = false;
    let mut execute = true;

    let mut children = Vec::new();

    let mut pgid: Option<i32> = None;
    let mut shell = 0;

    for (command, args, mut mode, outputDirection, group) in processes.0.into_iter() {
        if execute {
            if command.as_str() == "subshell" {
                subShell(processes.1.get(shell).unwrap().to_string());
                shell += 1;
            }
            else {
                let mut error = String::new();
                if !builtIns(command.clone(), args.clone(), &mut error) {
                    let mut error = String::new();

                    let mut prevStdout;
                    if !prevPiped {
                        prevStdout = Option::from(None);
                    } else {
                        let prevChild: &mut Child;
                        match children.last_mut() {
                            Some(child) => {
                                prevChild = child;
                                prevStdout = Option::from(Stdio::from(prevChild.stdout.take().unwrap()));
                            }
                            None => {
                                prevStdout = Option::from(None);
                            }
                        }
                    }
                    let mut stdout: Option<Stdio> = Option::from(None);
                    let mut stderr: Option<Stdio> = Option::from(None);
                    match mode.0[1] {
                        1 => {
                            match File::open(mode.1[1].clone()) {
                                Ok(file) => {
                                    prevStdout = Option::from(Stdio::from(file));
                                    prevPiped = true;
                                },
                                Err(_) => {
                                    eprintln!("Error opening file: {}", mode.1[1]);
                                    continue;
                                }
                            }
                        }
                        _ => {}
                    }
                    match mode.0[3] {
                        1 => {
                            mode.1[2] = mode.1[0].clone();
                            mode.0[2] = mode.0[0].clone();
                        },
                        2 => {
                            mode.1[0] = mode.1[2].clone();
                            mode.0[0] = mode.0[2].clone();
                        },
                        _ => {}
                    }
                    match mode.0[2] {
                        1 => {
                            let file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                            file.set_len(0).unwrap();
                            stderr = Option::from(Stdio::from(file));
                        }
                        2 => {
                            let file = OpenOptions::new().append(true).create(true).open(mode.1[2].clone()).unwrap();
                            stderr = Option::from(Stdio::from(file));
                        }
                        _ => {}
                    }
                    match mode.0[0] {
                        1 => {
                            let file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                            file.set_len(0).unwrap();
                            stdout = Option::from(Stdio::from(file));
                        }
                        2 => {
                            let file = OpenOptions::new().append(true).create(true).open(mode.1[0].clone()).unwrap();
                            stdout = Option::from(Stdio::from(file));
                        }
                        _ => {}
                    }
                    let child = buildCommand(command, args, prevStdout, stdout, stderr, &mut error, outputDirection.clone(), prevPiped, pgid);
                    match child {
                        Some(child) => {
                            if pgid.is_none() {
                                pgid = Some(child.id() as i32);
                            }
                            children.push(child);
                        },
                        None => {
                            eprint!("{}", error);
                        }
                    }
                    match outputDirection.as_str() {
                        "pipe" => {
                            prevPiped = true;
                            execute = true;
                        },
                        "then" => {
                            prevPiped = false;

                            match children.last_mut() {
                                Some(child) => {
                                    child.wait().unwrap();
                                    children.pop();
                                }
                                None => {}
                            }

                            pgid = None;

                            execute = true;
                        },
                        "or" => {
                            prevPiped = false;

                            let exitCode;

                            match children.last_mut() {
                                Some(child) => {
                                    exitCode = child.wait().unwrap();
                                    children.pop();
                                    if exitCode.success() {
                                        execute = false;
                                    } else {
                                        execute = true;
                                        pgid = None;
                                    }
                                }
                                None => {
                                    execute = true;
                                }
                            }

                            children.pop();
                        },
                        "and" => {
                            prevPiped = false;

                            let exitCode;

                            match children.last_mut() {
                                Some(child) => {
                                    exitCode = child.wait().unwrap();
                                    children.pop();
                                    if exitCode.success() {
                                        execute = true;
                                    } else {
                                        execute = false;
                                        pgid = None;
                                    }
                                }
                                None => {
                                    execute = false;
                                }
                            }

                            children.pop();
                        },
                        "background" => {
                            prevPiped = false;

                            execute = true;

                            let mut child = children.pop().unwrap();
                            children.pop();
                            thread::spawn(move || {
                                child.wait().unwrap();
                            });
                        }
                        _ => {
                            prevPiped = false;
                            execute = true;
                        }
                    }
                }
                else {
                    eprint!("{}", error);
                }
            }
        }
    }

    if let Some(pgid) = pgid {
        unsafe {
            libc::tcsetpgrp(libc::STDIN_FILENO, pgid);
        }
    }

    for mut child in children {
        child.wait().unwrap();
    }
}

fn builtIns (command: String, args : Vec<String>, error: &mut String) -> bool{
    match command.as_str() {
        "cd" => {
            if args.len() > 1 {
                *error = "Too many arguments\n".to_string();
            } else if args.len() == 0 {
                set_current_dir(env::home_dir().unwrap()).unwrap();
            } else {
                let mut newDir = env::current_dir().unwrap();
                newDir.push(args[0].clone());
                if newDir.exists() {
                    set_current_dir(newDir).unwrap();
                }
                else {
                    *error = "No such directory\n".to_string();
                }
            }
            true
        },
        "exit" => {
            if args.len() > 1 {
                *error = "Too many arguments\n".to_string();
            } else if args.len() == 0 {
                std::process::exit(0);
            } else {
                match args[0].parse::<i32>() {
                    Ok(_) => {
                        std::process::exit(args[0].parse::<i32>().unwrap());
                    },
                    Err(_) => {
                        *error = "Invalid argument: ".to_string()+ args[0].as_str()+"\n";
                    }
                }
            }
            true
        },
        _ => {
            false
        }
    }
}