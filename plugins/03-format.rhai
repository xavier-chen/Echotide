// {"name":"英文大写","trigger":"大写","about":"把英文转为大写并输入","permissions":["type","answer"]}
if arg == "" { [answer("试试「大写 hello world」")] }
else { [write(arg.to_upper())] }
