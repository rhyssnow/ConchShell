use std::env;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use os_pipe::PipeWriter;

pub(crate) fn parse (input: String) -> (Vec<(String, Vec<String>, ([i32; 4], [String; 3]), String)>, Vec<String>, Vec<String>)  {
    let mut arguments: Vec<String> = Vec::new();
    let mut argument = String::new();
    let mut commandFound;
    let mut string = false;
    let mut subShell = false;
    let mut isCommandGroup = false;
    let mut commandGroup = String::new();
    let mut commandGroups = Vec::new();
    let mut processes: Vec<(String, Vec<String>, ([i32; 4], [String; 3]), String)> = Vec::new();
    let mut subShells: Vec<String> = Vec::new();
    let mut subshell= String::new();

    for character in input.chars() {
        if subShell {
            if character == ')' {
                subShell = false;
                subShells.push(subshell);
                arguments.push("subShell".to_string());
                subshell = String::new();
            }
            else {
                subshell.push(character);
            }
        }
        else if isCommandGroup {
            if character == '}' {
                isCommandGroup = false;
                commandGroups.push(commandGroup);
                arguments.push("commandGroup".to_string());
                commandGroup = String::new();
            }
            else {
                commandGroup.push(character);
            }
        }
        else {
            if character == '{' {
                isCommandGroup = true;
            }
            else if character == '(' {
                subShell = true;
            } else if character == "'".chars().nth(0).unwrap() || character == '"' {
                string = !string;
            } else if character != ' ' || string {
                argument.push(character);
            } else if argument.len() > 0 && !string {
                arguments.push(argument);
                argument = String::new();
            }
        }
    }
    if argument.len() > 0 {
        arguments.push(argument);
    }

    commandFound = false;
    let mut newProcess: (String, Vec<String>, ([i32; 4], [String; 3])) = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));

    for argument in arguments.iter_mut() {
        if !commandFound {
            newProcess.0 = argument.clone();
            commandFound = true;
        }
        else {
            commandFound = false;
            match argument.as_str() {
                "|" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "pipe".to_string()));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                }
                "2|" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "errPipe".to_string()));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                }
                "&|" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "doublePipe".to_string()));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                }
                "||" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "or".to_string()));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                }
                "&&" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "and".to_string()));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                }
                ";" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "then".to_string()));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                }
                "&" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "background".to_string()));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                }
                _ => {
                    commandFound = true;
                    newProcess.1.push(argument.clone());
                }
            }
        }
    }

    processes.push((newProcess.0, newProcess.1, newProcess.2, "normal".to_string()));

    for process in processes.iter_mut() {
        let mut argumentPush = Vec::new();
        let mut file = 0;
        let mut removeArg = Vec::new();
        for argument in process.1.iter_mut() {
            match argument.as_str() {
                ">" => {
                    file = 1;
                    process.2.0[0] = 1
                },
                ">>" => {
                    file = 1;
                    process.2.0[0] = 2
                },
                "2>" => {
                    file = 3;
                    process.2.0[2] = 1
                },
                "2>>" => {
                    file = 3;
                    process.2.0[2] = 2
                },
                "<" => {
                    file = 2;
                    process.2.0[1] = 1
                },
                "2>&1" => {
                    process.2.0[3] = 1
                },
                "1>&2" => {
                    process.2.0[3] = 2
                },
                _ => {
                    match file {
                        1 => {
                            process.2.1[0] = argument.clone();
                            removeArg.push(argument.clone());
                        },
                        2 => {
                            process.2.1[1] = argument.clone();
                            removeArg.push(argument.clone());
                        },
                        3 => {
                            process.2.1[2] = argument.clone();
                            removeArg.push(argument.clone());
                        },
                        _ => {
                            if argument.len() > 1 {
                                if argument.chars().nth(0).unwrap() == '-' && argument.chars().nth(1).unwrap() != '-' && argument.len() > 1 {
                                    for _ in 0..argument.len() - 2 {
                                        argumentPush.push("-".to_string() + &argument.chars().nth(1).unwrap().to_string());
                                        argument.remove(1);
                                    }
                                }
                                else if argument.chars().nth(0).unwrap() == '$' {
                                    argument.remove(0);
                                    *argument = match env::var(argument.clone()) {
                                        Ok(value) => value,
                                        Err(_) => {
                                            removeArg.push(argument.clone());
                                            argument.clone()
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for arg in removeArg {
            let pos = process.1.iter().position(|x| x == &arg).unwrap();
            process.1.remove(pos);
        }
        let mut removals = 0;
        const REDIRECTIONS: [&str; 7] = [">" , ">>" , "<", "2>", "2>>", "2>&1", "1>&2"];
        for argument in process.1.iter() {
            if REDIRECTIONS.contains(&argument.as_str()) {
                removals += 1;
            }
        }
        for _ in 0..removals {
            let pos = process.1.iter().position(|x| REDIRECTIONS.contains(&&**x)).unwrap();
            process.1.remove(pos);
        }
        process.1.append(&mut argumentPush);
    }

    (processes, subShells, commandGroups)
}


pub(crate) fn buildCommand (command: String, args : Vec<String>, prevStdin: Option<Stdio>, fileOut: Option<PipeWriter>, fileErr: Option<PipeWriter>, error: &mut String, mode: String, pgid: Option<i32>, merge: i32) -> Option<Child> {
    let mut commandResult = Command::new(command);
    commandResult.process_group(pgid.unwrap_or(0));
    commandResult.args(args).stderr(Stdio::inherit()).stdout(Stdio::inherit()).stdin(Stdio::inherit());

    if mode.as_str() == "pipe" || mode.as_str() == "doublePipe" {
        commandResult.stdout(Stdio::piped());
    }
    if mode.as_str() == "errPipe" || mode.as_str() == "doublePipe" {
        commandResult.stderr(Stdio::piped());
    }
    if prevStdin.is_some() {
        commandResult.stdin(prevStdin.unwrap());
    }

    match fileOut {
        Some(pipe) => {
            commandResult.stdout(pipe.try_clone().unwrap());
            if merge == 1 {
                commandResult.stderr(pipe.try_clone().unwrap());
            }
        }
        None => {}
    }

    match fileErr {
        Some(pipeErr) => {
            commandResult.stderr(pipeErr.try_clone().unwrap());
            if merge == 2 {
                commandResult.stdout(pipeErr.try_clone().unwrap());
            }
        }
        None => {}
    }

    let result = commandResult.spawn();

    let command;
    match result {
        Ok(child) => command = child,
        Err(..) => {
            *error = result.unwrap_err().to_string() + "\n";
            return None},
    };
    Some(command)
}