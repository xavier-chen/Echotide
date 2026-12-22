// {"name":"会议主题","trigger":"会议","about":"把会议主题加上方括号前缀","permissions":["type","answer"]}
if arg == "" { [answer("请说出会议主题")] }
else { [write("【会议】" + arg)] }
