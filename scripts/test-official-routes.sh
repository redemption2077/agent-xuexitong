#!/usr/bin/env bash
# Pure Foundation / JVM tests. Does not start a WebView, emulator or device.
set -euo pipefail
cd "$(dirname "$0")/.."
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
if [[ -n "${JAVA_HOME:-}" ]]; then export PATH="$JAVA_HOME/bin:$PATH"; fi
cat > "$scratch/main.swift" <<'SWIFT'
import Foundation
var total = 0
while let line = readLine() {
    let parts = line.split(separator:" ").map(String.init)
    let p = OfficialPage(parts[0],parts[1])
    let result:Bool
    switch parts[2] {
    case "open": result = p != nil
    case "visit": result = p?.allows(URL(string:parts[3])!) == true
    case "next": result = p?.nextCard(parts[3]) != nil
    default: fatalError()
    }
    precondition(result == (parts.last == "yes"), line)
    total += 1
}
print("Swift policy", total)
SWIFT
cat > "$scratch/Check.java" <<'JAVA'
package org.axxt.client;
public class Check {
    public static void main(String[] argv) throws Exception {
        var lines=new java.io.BufferedReader(new java.io.InputStreamReader(System.in));
        int total=0;
        for(String row;(row=lines.readLine())!=null;total++) {
            String[] v=row.split(" ");
            OfficialPage page=OfficialPage.create(v[0],v[1]);
            boolean result=page!=null && (v[2].equals("open") ||
                (v[2].equals("visit") && page.allows(v[3])) ||
                (v[2].equals("next") && page.nextCard(v[3])!=null));
            if(result!=v[v.length-1].equals("yes"))throw new AssertionError(row);
        }
        System.out.println("Java policy "+total);
    }
}
JAVA
python3 - <<'PY' > "$scratch/cases"
from itertools import product
for modern, grouped, answer in product([False, True], repeat=3):
    layout = 'renwuNew' if modern else 'renwu'
    mode = 'stu' if grouped else 'notGroup'
    action = 'ForAnswer' if answer else 'AndAnsDetail'
    suffix = '' if grouped else 'NotGroup'
    rev = '_new' if modern else ''
    group = f'https://mobilelearn.chaoxing.com/page/{layout}/{mode}/taskDetailStu{action}{suffix}{rev}?activeId=68&courseId=11&classId=21&fid=102&returnType=3'
    print('group',group,'open yes')
    print('group',group,'visit',group.replace('68','69'),'no')
    print('group',group.replace('/'+mode+'/', '/notGroup/' if grouped else '/stu/'),'open no')
    print('group',group.replace('68','６８'),'open no')
    print('group',group+'&activeId=68','open no')
study = 'https://mooc1.chaoxing.com/mooc-ans/knowledge/cards?clazzid=21&courseid=11&knowledgeid=102&num=0&ut=s&cpi=300&mooc2=1'
course = 'https://mooc1.chaoxing.com/visit/stucoursemiddle?courseid=11&clazzid=21&cpi=300&ismooc2=1&v=2'
chat = 'https://fe.chaoxing.com/front/webim/index.html'
notice = 'https://notice.chaoxing.com/pc/notice/myNotice'
exam = 'https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist'
live = 'https://zhibo.chaoxing.com/1010000000000099'
acts = 'https://mobilelearn.chaoxing.com/page/active/stuActiveList?courseid=11&clazzid=21&cpi=300&ut=s'
for kind,address in [('chat',chat),('notice',notice),('study',study),('course',course),('exam',exam),('live',live),('live',acts),('live',study)]:
    print(kind,address,'open yes')
    print(kind,address,'visit',address,'yes')
    for bad in [address+'#extra',address+'&more=1',address.replace('https:', 'http:'),
                address.replace('https://','https://wrong@'),address.replace('.com/','.com:443/'),
                address.replace('.com/','.com.example.invalid/'),address.replace('.com/','.com/%2e%2e/')]:
        print(kind,bad,'open no')
    for dest in [address.replace('https:', 'http:'),address.replace('https://','https://wrong@'),
                 address.replace('.com/','.com.example.invalid/'),address.replace('.com/','.com/%2e%2e/')]:
        print(kind,address,'visit',dest,'no')
for field,other in [('num=0','num=1'),('num=0','num=32'),('knowledgeid=102','knowledgeid=103'),
                      ('clazzid=21','clazzid=22'),('courseid=11','courseid=12'),('cpi=300','cpi=301')]:
    print('study',study,'next',study.replace(field,other),'yes' if other=='num=1' else 'no')
redirect='https://mooc2-ans.chaoxing.com/mooc2-ans/mycourse/studentcourse?courseid=11&clazzid=21&cpi=300'
print('course',course,'visit',redirect,'yes')
print('course',course,'visit',redirect+'&clazzid=22','no')
print('course',course,'visit',redirect.replace('courseid=11','courseid=22'),'no')
print('course',course,'visit',exam,'no')
print('live',acts,'visit',live,'yes')
print('chat',chat,'visit',chat+'#/list','yes')
print('notice',notice,'visit','https://notice.chaoxing.com/pc/notice/detail?id=11','yes')
print('study',study,'visit',exam,'no')
print('exam',exam,'visit',study,'no')
print('chat',chat,'visit',notice,'no')
print('notice',notice,'visit',chat,'no')
profile='https://passport2.chaoxing.com/mooc/accountManage'
print('profile',profile,'open yes')
print('profile',profile,'visit',profile,'yes')
print('profile',profile,'visit',profile+'?other=1','no')
print('profile',profile+'/other','open no')
print('profile',profile,'visit',chat,'no')
graph='https://stat2-ans.chaoxing.com/study-knowledge/index?courseId=11&clazzId=21'
alternate=graph.replace('/study-knowledge/','/stat2/study-knowledge/')
print('graph',graph,'open yes')
print('graph',alternate,'open yes')
print('graph',graph,'visit',alternate,'yes')
for invalid in [alternate.replace('=11','=12'),alternate.replace('=21','=22'),graph+'#control',graph+'&extra=1',graph+'?x']:
    print('graph',graph,'visit',invalid,'no')
sync='https://x.chaoxing.com/course/begin?connectCode='
for code in ['ABCD','AB12Z','AB1','ABCDE6','abCD','ABCD&other=1','ABCD#anything','A000?']:
    print('live',sync+code,'open', 'yes' if code in ['ABCD','AB12Z'] else 'no')
print('live',sync+'ABCD','visit',live,'no')
print('live',sync+'ABCD','visit',sync+'XYZ1','no')
for prefix in ['vclass/page', 'screen/vclass']:
    micro=f'https://appswh.chaoxing.com/{prefix}/view/'
    for code in ['a-Z_9','Z'*96,'A'*97,'abc/extra','abc#other','abc?x=1','a%2Fb']:
        print('live',micro+code,'open','yes' if code in ['a-Z_9','Z'*96] else 'no')
    print('live',micro+'abc','visit',micro+'def','no')
    print('live',micro+'abc','visit',live,'no')
for suffix in ['mooc2-ans/ai-evaluate/v2/answer','mooc2-ans-vue/situationalDialogue']:
    target=f'https://mooc2-ans.chaoxing.com/{suffix}?courseid=11&clazzid=21&cpi=300&publishRelationUuid=00000000-1111-4222-8333-111111111111'
    print('course',target,'open yes')
    print('course',target,'visit',target,'yes')
    print('course',target,'visit',redirect,'no')
    print('course',target,'visit',target.replace('clazzid=21','clazzid=22'),'no')
    print('course',target+'#other','open no')
    print('course',target.replace('-1111-','-xyz-'),'open no')
    print('study',target,'open no')
PY
swiftc apps/ios/OfficialPage.swift "$scratch/main.swift" -o "$scratch/route-test"
"$scratch/route-test" < "$scratch/cases"
javac -encoding UTF-8 --release 11 -d "$scratch" apps/android/src/org/axxt/client/OfficialPage.java "$scratch/Check.java"
java -cp "$scratch" org.axxt.client.Check < "$scratch/cases"
