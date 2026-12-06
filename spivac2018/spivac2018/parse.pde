class Parse
{
  QSort2 qsort;
  int dataSize, maxPartials;
  float maxContour;
  float fMax, fMin, aMax, aMin;
  float[][] freq;
  float[][] amp;
  float[] time;
  float[] contour;
  String[] lines;
  boolean loaded;
  String fullpath, shortName;

  Parse()
  {
    loaded = false;
    maxPartials = 1;
    maxContour = 0.0;
    dataSize = 1;
    qsort = new QSort2();
  }

  void go()
  { 
    loaded = false;
    selectInput("Select SPEAR analysis to process:", "parse.drop");
    /*    if (fn != null)
     {
     setName(fn);
     loadData(fn);
     loaded = true;
     }*/
  }

  void setName(String f)
  {
    String[] s = split(f, '.');
    shortName = s[0];
  }

  void loadData(String fn)
  {
    fullpath = fn;
    println("opening file "+fn);
    lines = loadStrings(fn);
    String[] id = split(lines[0], ' ');
    if (id[0].equals("SpIVAC:"))
    {
      importSpivac();
    } else if (id[0].equals("pd-spivac")) 
    {
      importPd();
    } else
    {
      String[] splitline = split(lines[3], ' ');
      dataSize = int(splitline[1]);
      findMaxPartials();
      freq = new float[dataSize][maxPartials];
      amp = new float[dataSize][maxPartials];
      time = new float[dataSize];
      contour = new float[dataSize];
      for (int ii=0; ii<dataSize; ii++)
      {
        time[ii] = 0.0;
        contour[ii] = 0.0;
        for (int kk=0; kk<maxPartials; kk++)
        {
          freq[ii][kk] = 0.0;
          amp[ii][kk] = 0.0;
        }
      }
      setData();
      sortData();
    }
    if (maxPartials < depth) depth = maxPartials;
  }

  void importSpivac()
  {
    dataSize = (lines.length-2)/6;
    println("importing SpIVAC file: "+dataSize+ " elements.");
    findMaxSpivacPartials();
    freq = new float[dataSize][maxPartials];
    amp = new float[dataSize][maxPartials];
    time = new float[dataSize];
    contour = new float[dataSize];
    for (int ii=0; ii<dataSize; ii++)
    {
      time[ii] = 0.0;
      contour[ii] = 0.0;
      for (int kk=0; kk<maxPartials; kk++)
      {
        freq[ii][kk] = 0.0;
        amp[ii][kk] = 0.0;
      }
    }
    setSpivacData();
  }

  void importPd()
  {
    dataSize = lines.length-1;
    println("importing Pd SpIVAC file: "+dataSize+" elements.");
    for (int ii=1; ii<lines.length; ii++)
    {
      int tempPartials = int(split(lines[ii],' ')[1]);
      if (tempPartials > maxPartials) maxPartials = tempPartials;
    }
        freq = new float[dataSize][maxPartials];
    amp = new float[dataSize][maxPartials];
    time = new float[dataSize];
    contour = new float[dataSize];
    for (int ii=0; ii<dataSize; ii++)
    {
      time[ii] = 0.0;
      contour[ii] = 0.0;
      for (int kk=0; kk<maxPartials; kk++)
      {
        freq[ii][kk] = 0.0;
        amp[ii][kk] = 0.0;
      }
    }
    setPdData();
  }

  void findMaxSpivacPartials()
  {
    maxPartials = 1;
    for (int ii=0; ii<dataSize; ii++)
    {
      String[] oneLine = split(lines[nthSpivacFreqLine(ii)], ' ');
      maxPartials = max(maxPartials, oneLine.length-3);
    }
    println("max number of partials: "+maxPartials);
  }

  int nthSpivacTimeLine(int index)
  {
    int val = 6*index + 2;
    return val;
  }

  int nthSpivacFreqLine(int index)
  {
    int val = 6*index + 3;
    return val;
  }

  int nthSpivacAmpLine(int index)
  {
    int val = 6*index + 4;
    return val;
  }
  void sortData()
  {
    for (int ii=0; ii<dataSize; ii++)
    {
      qsort.go(amp[ii], freq[ii]);
    }
  }

  void setData()
  {
    aMax = 0;
    aMin = 1;
    fMax = 0;
    fMin = 44100;
    maxContour = 0.0;
    float f, a;
    String[] splitline;
    for (int ii=0; ii<dataSize; ii++)
    {
      contour[ii]=0.0;
      splitline = split(lines[ii+5], ' ');
      time[ii] = float(splitline[0]);
      for (int kk=0; kk<int(splitline[1]); kk++)
      {
        f = float(splitline[freqpos(kk)]);
        a = float(splitline[amppos(kk)]);
        fMax = max(f, fMax);
        fMin = min(f, fMin);
        aMax = max(a, aMax);
        aMin = min(a, aMin);
        freq[ii][kk] = f;
        amp[ii][kk] = a;
        contour[ii]+=a;
      }
      maxContour = max(contour[ii], maxContour);
    }
  }

  void setSpivacData()
  {
    aMax = 0;
    aMin = 1;
    fMax = 0;
    fMin = 44100;
    maxContour = 0.0;
    float f, a;
    String[] aline, fline, tline;
    for (int ii=0; ii<dataSize; ii++)
    {
      contour[ii] = 0.0;
      aline = split(lines[nthSpivacAmpLine(ii)], ' ');
      fline = split(lines[nthSpivacFreqLine(ii)], ' ');
      tline = split(lines[nthSpivacTimeLine(ii)], ' ');
      time[ii] = float(tline[1]);
      int numPartials = aline.length-3;
      for (int kk=0; kk<numPartials; kk++)
      {
        f = float(fline[kk+3]);
        a = float(aline[kk+3]);
        fMax = max(f, fMax);
        fMin = min(f, fMin);
        aMax = max(a, aMax);
        aMin = min(a, aMin);
        freq[ii][numPartials-kk-1] = f;
        amp[ii][numPartials-kk-1] = a;
        contour[ii]+=a;
      }
      maxContour = max(contour[ii], maxContour);
    }
  }

  void setPdData()
  {
    aMax = 0;
    aMin = 1;
    fMax = 0;
    fMin = 44100;
    maxContour = 0.0;
    for (int ii=0; ii<dataSize; ii++)
    {
      contour[ii] = 0.0;
      String[] thisline = split(lines[ii+1], ' ');
      time[ii] = float(thisline[0]);
      int numPartials = int(thisline[1]);
      for (int kk=0; kk<numPartials; kk++)
      {
        float f = float(thisline[3+(kk*3)]);
        float a = float(thisline[4+(kk*3)]);
        fMax = max(f, fMax);
        fMin = min(f, fMin);
        aMax = max(a, aMax);
        aMin = min(a, aMin);
        freq[ii][numPartials-kk-1] = f;
        amp[ii][numPartials-kk-1] = a;
        contour[ii]+=a;
      }
      maxContour = max(contour[ii], maxContour);
    }
  }

  void findMaxPartials()
  {
    maxPartials = 1;
    String[] eachline;
    for (int ii=0; ii<dataSize; ii++)
    {
      eachline = split(lines[ii+5], ' ');
      maxPartials = max(maxPartials, int(eachline[1]));
    }
  }

  int freqpos(int n)
  {
    int f = (3*n)+3;
    return f;
  }

  int amppos(int n)
  {
    int a = (3*n)+4;
    return a;
  }

  float nthFreq(int pos, int n)
  {
    float val = 0.0;
    if (pos<freq.length&&n<freq[0].length)
    {
      val = freq[pos][maxPartials - (n+1)];
    }
    return val;
  }

  float nthAmp(int pos, int n)
  {
    float val = 0.0;
    if (pos<amp.length&&n<amp[0].length)
    {
      val = amp[pos][maxPartials - (n+1)];
    }
    return val;
  }

  float getTime(int pos)
  {
    float val = 0.0;
    if (pos<time.length)
    {
      val = time[pos];
    }
    return val;
  }

  float getContour(int pos)
  {
    float val = 0.0;
    if (pos<contour.length&&pos>=0)
    {
      val = contour[pos];
    }
    return val;
  }
}

class QSort2
{
  int num;
  float temp;
  float testMin;
  int testMinPos;

  void go (float a[], float b[])
  {
    num = a.length;
    qsort (a, b, 0, num-1);
  }

  void qsort (float[] a, float[] b, int left, int right)
  {
    int pivot2, l_hold, r_hold;
    float pivota, pivotb;
    l_hold = left;
    r_hold = right;
    pivota = a[left];
    pivotb = b[left];

    while (left < right)
    {
      while ((a[right] >= pivota) && (left < right))
      right--;
      if (left != right)
      {
        a[left] = a[right];
        b[left] = b[right];
        left++;
      }
      while ((a[left] <= pivota) && (left < right))
      left++;
      if (left != right)
      {
        a[right] = a[left];
        b[right] = b[left];
        right--;
      }
    }

    a[left] = pivota;
    b[left] = pivotb;
    pivot2 = left;
    left = l_hold;
    right = r_hold;
    if (left < pivot2)
    qsort(a, b, left, pivot2-1);
    if (right > pivot2)
    qsort(a, b, pivot2+1, right);
  }
}
