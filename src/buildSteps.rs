use std::env;
use std::env::set_current_dir;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

pub(crate) fn parse (input: String) -> (Vec<(String, Vec<String>, ([i32; 4], [String; 3]), String, i32)>, Vec<String>, Vec<(i32, ([i32; 4], [String; 3]))>)  {
    let mut arguments: Vec<(String, i32)> = Vec::new();
    let mut argument = String::new();
    let mut commandFound;
    let mut string = false;
    let mut subShell = false;
    let mut processes: Vec<(String, Vec<String>, ([i32; 4], [String; 3]), String, i32)> = Vec::new();
    let mut subShells: Vec<String> = Vec::new();
    let mut subshell= String::new();
    let mut currentGroup = 0;
    let mut maxGroup = 0;

    for character in input.chars() {
        if subShell {
            if character == ')' {
                subShell = false;
                subShells.push(subshell);
                arguments.push(("subshell".to_string(), 0));
                subshell = String::new();
                continue
            }
            subshell.push(character);
        }
        else {
            if character == '{' {
                currentGroup = maxGroup + 1;
                maxGroup += 1;
            }
            else if character == '}'  {
                arguments.push((argument, currentGroup,));
                argument = String::new();
                currentGroup = 0;
            }
            else if character == '(' {
                subShell = true;
            } else if character == "'".chars().nth(0).unwrap() || character == '"' {
                string = !string;
            } else if character != ' ' || string {
                argument.push(character);
            } else if argument.len() > 0 && !string {
                arguments.push((argument, currentGroup));
                argument = String::new();
            }
        }
    }
    if argument.len() > 0 {
        arguments.push((argument, currentGroup));
    }

    commandFound = false;
    let mut newProcess: (String, Vec<String>, ([i32; 4], [String; 3])) = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));

    let mut prevGroup = 0;
    let mut inBetween = false;
    let mut groupThings: Vec<(i32, ([i32; 4], [String; 3]))> = Vec::new();

    let mut file = 0;
    let mut groupThing = (0, ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));

    for argument in arguments.iter_mut() {
        if !commandFound {
            newProcess.0 = argument.clone().0;
            currentGroup = argument.1;
            commandFound = true;
        }
        else {
            commandFound = false;
            match argument.0.as_str() {
                "|" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "pipe".to_string(), currentGroup));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    groupThings.push(groupThing);
                    groupThing = (0, ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    inBetween = false;
                }
                "||" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "or".to_string(), currentGroup));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    groupThings.push(groupThing);
                    groupThing = (0, ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    inBetween = false;
                }
                "&&" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "and".to_string(), currentGroup));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    groupThings.push(groupThing);
                    groupThing = (0, ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    inBetween = false;
                }
                ";" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "then".to_string(), currentGroup));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    groupThings.push(groupThing);
                    groupThing = (0, ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    inBetween = false;
                }
                "&" => {
                    processes.push((newProcess.0, newProcess.1, newProcess.2, "background".to_string(), currentGroup));
                    newProcess = (String::new(), Vec::new(), ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    groupThings.push(groupThing);
                    groupThing = (0, ([0, 0, 0, 0], [String::new(), String::new(), String::new()]));
                    inBetween = false;
                }
                _ => {
                    if (prevGroup != argument.1 && prevGroup != 0) || inBetween {
                        inBetween = true;
                        commandFound = true;

                        match argument.0.as_str() {
                            ">" => {
                                file = 1;
                                groupThing.0 = currentGroup;
                                groupThing.1.0[0] = 1
                            },
                            ">>" => {
                                file = 1;
                                groupThing.0 = currentGroup;
                                groupThing.1.0[0] = 2
                            },
                            "2>" => {
                                file = 3;
                                groupThing.0 = currentGroup;
                                groupThing.1.0[2] = 1
                            },
                            "2>>" => {
                                file = 3;
                                groupThing.0 = currentGroup;
                                groupThing.1.0[2] = 2
                            },
                            "<" => {
                                file = 2;
                                groupThing.0 = currentGroup;
                                groupThing.1.0[1] = 1
                            },
                            "2>&1" => {
                                groupThing.0 = currentGroup;
                                groupThing.1.0[3] = 1
                            },
                            "1>&2" => {
                                groupThing.0 = currentGroup;
                                groupThing.1.0[3] = 2
                            },
                            _ => {
                                match file {
                                    1 => {
                                        groupThing.1.1[0] = argument.clone().0;
                                    },
                                    2 => {
                                        groupThing.1.1[1] = argument.clone().0;
                                    },
                                    3 => {
                                        groupThing.1.1[2] = argument.clone().0;
                                    },
                                    _ => {}
                                }
                            }
                        }
                    }
                    else if !inBetween {
                        commandFound = true;
                        newProcess.1.push(argument.clone().0);
                    }
                }
            }
        }
        prevGroup = argument.1;
    }
    for (i,thing) in groupThings.clone().iter().enumerate() {
        if thing.0 == 0 {
            groupThings.remove(i);
        }
    }

    processes.push((newProcess.0, newProcess.1, newProcess.2, "normal".to_string(), currentGroup));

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
                                            println!("Error reading argument: {}", argument);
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

    (processes, subShells, groupThings)
}


pub(crate) fn buildCommand (command: String, args : Vec<String>, prevStdin: Option<Stdio>, fileOut: Option<Stdio>, fileErr: Option<Stdio>, error: &mut String, mode: String, prevPipe: bool, pgid: Option<i32>) -> Option<Child> {
    let mut commandResult = Command::new(command);
    commandResult.process_group(pgid.unwrap_or(0));
    commandResult.args(args).stderr(Stdio::inherit()).stdout(Stdio::inherit()).stdin(Stdio::inherit());

    if mode.as_str() == "pipe" {
        commandResult.stdout(Stdio::piped());
    }
    if prevPipe && prevStdin.is_some() {
        commandResult.stdin(prevStdin.unwrap());
    }
    else if prevPipe {
        commandResult.stdin(Stdio::piped());
        eprintln!("piped stdout value is null")
    }

    if fileOut.is_some() {
        commandResult.stdout(fileOut.unwrap());
    }
    if fileErr.is_some() {
        commandResult.stderr(fileErr.unwrap());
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