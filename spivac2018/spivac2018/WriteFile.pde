class WriteFile
{
  PrintWriter fileOut;
  String filenameOut;
  
  WriteFile()
  {
    filenameOut = "";
    fileOut = createWriter("temp.txt");
  }
  
  void openWriter(String fn)
  {
    fileOut.flush();
    fileOut.close();
    String dateStamp = nf(month(),2)+nf(day(),2)+nf(year()-2000,2)+"_"+nf(hour(),2)+nf(minute(),2);
    String[] path = split(fn,'.');
    String newfn = path[0]+"_"+dateStamp+".txt";
    println("Creating file "+newfn+".");
    fileOut = createWriter(newfn);
  }
  
  void addLine(String x)
  {
    fileOut.println(x);
  }
  
  void end()
  {
    fileOut.flush();
    fileOut.close();
  }
}
