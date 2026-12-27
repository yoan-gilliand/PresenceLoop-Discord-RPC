// Pretend Discord: accepts connections, prints frames. argv[1]=mode ok|badid|error|hang|ping|garbage|drop
#include <windows.h>
#include <stdio.h>
#include <string.h>
static void snd(HANDLE p,DWORD op,const char*s,int split){DWORD n,l=strlen(s);char b[9000];memcpy(b,&op,4);memcpy(b+4,&l,4);memcpy(b+8,s,l);
 if(split){WriteFile(p,b,5,&n,0);FlushFileBuffers(p);Sleep(80);WriteFile(p,b+5,l+3,&n,0);}else WriteFile(p,b,l+8,&n,0);}
static int rd(HANDLE p,void*b,DWORD n){DWORD g,t=0;while(t<n){if(!ReadFile(p,(char*)b+t,n-t,&g,0)||!g)return 0;t+=g;}return 1;}
int main(int c,char**v){const char*m=c>1?v[1]:"ok";int first=1;setvbuf(stdout,0,_IONBF,0);
 for(;;){HANDLE p=CreateNamedPipeA("\\\\.\\pipe\\discord-ipc-0",PIPE_ACCESS_DUPLEX,0,1,65536,65536,0,0);
  ConnectNamedPipe(p,0);printf("%lu CONNECT\n",GetTickCount());DWORD h[2];static char b[70000];
  while(rd(p,h,8)&&h[1]<sizeof b-1&&rd(p,b,h[1])){b[h[1]]=0;printf("%lu op%lu %s\n",GetTickCount(),h[0],b);
   if(h[0]==0){if(!strcmp(m,"badid")){snd(p,2,"{\"code\":4000,\"message\":\"Invalid Client ID\"}",0);FlushFileBuffers(p);break;}
    if(!strcmp(m,"hang"))continue;
    if(!strcmp(m,"garbage")){DWORD n;char g[64];memset(g,0xff,64);WriteFile(p,g,64,&n,0);continue;}
    snd(p,1,"{\"cmd\":\"DISPATCH\",\"data\":{\"v\":1,\"user\":{\"id\":\"1\",\"username\":\"username\",\"global_name\":\"your name\"}},\"evt\":\"READY\",\"nonce\":null}",1);
    if(!strcmp(m,"ping"))snd(p,3,"{\"x\":1}",0);}
   if(h[0]==1){if(!strcmp(m,"drop")&&first){first=0;break;}
    if(!strcmp(m,"error"))snd(p,1,"{\"cmd\":\"SET_ACTIVITY\",\"data\":{\"code\":4000,\"message\":\"child activity fails validation\"},\"evt\":\"ERROR\",\"nonce\":\"1\"}",0);
    else snd(p,1,"{\"cmd\":\"SET_ACTIVITY\",\"data\":{},\"evt\":null,\"nonce\":\"1\"}",0);}
  }
  printf("%lu CLOSED\n",GetTickCount());DisconnectNamedPipe(p);CloseHandle(p);}}
