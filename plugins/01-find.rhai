// {"name":"页内查找","trigger":"页内查找","about":"在当前窗口查找关键词","permissions":["key","type","answer"]}
if arg == "" { [answer("试试「页内查找 听澜」")] }
else { [key("find"), write(arg)] }
