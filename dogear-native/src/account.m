// Native sign-in uses the user's browser. Only the one-time grant returns by
// URL. The library credential stays in Keychain and is never handed to Rust.
#import <AppKit/AppKit.h>
#import <AuthenticationServices/AuthenticationServices.h>
#import <Security/Security.h>
#import <CommonCrypto/CommonDigest.h>

static NSString *const site = @"https://greatfriendsgames.com";
static NSString *const scheme = @"com.larsbrubaker.dogear";
static NSMutableArray<NSData *> *events;
static NSData *lastEvent;
static NSString *libraryAccess;
static NSUInteger generation;
static ASWebAuthenticationSession *login;
static NSURLSession *client;
static BOOL locked;

static void notify(NSDictionary *value) {
    [events addObject:[NSJSONSerialization dataWithJSONObject:value options:0 error:nil]];
}
static void failure(NSString *message) {notify(@{@"error":message});}
static NSString *encoded(const void *bytes, NSUInteger count) {
    NSString *s = [[NSData dataWithBytes:bytes length:count] base64EncodedStringWithOptions:0];
    return [[[s stringByReplacingOccurrencesOfString:@"+" withString:@"-"]
            stringByReplacingOccurrencesOfString:@"/" withString:@"_"]
            stringByReplacingOccurrencesOfString:@"=" withString:@""];
}

static NSDictionary *item(void) {
    return @{(__bridge id)kSecClass:(__bridge id)kSecClassGenericPassword,
             (__bridge id)kSecAttrService:scheme,
             (__bridge id)kSecAttrAccount:@"Great Friends Games library"};
}

static BOOL store(NSString *token) {
    NSDictionary *query=item();
    if (!token) {
        OSStatus rc=SecItemDelete((__bridge CFDictionaryRef)query);
        return rc==errSecSuccess || rc==errSecItemNotFound;
    }
    NSDictionary *change=@{(__bridge id)kSecValueData:[token dataUsingEncoding:NSUTF8StringEncoding]};
    OSStatus rc=SecItemUpdate((__bridge CFDictionaryRef)query,(__bridge CFDictionaryRef)change);
    if (rc!=errSecItemNotFound) return rc==errSecSuccess;
    NSMutableDictionary *entry=query.mutableCopy;
    [entry addEntriesFromDictionary:change];
    entry[(__bridge id)kSecAttrAccessible]=(__bridge id)kSecAttrAccessibleWhenUnlockedThisDeviceOnly;
    return SecItemAdd((__bridge CFDictionaryRef)entry,NULL)==errSecSuccess;
}

@interface Connection : NSObject <ASWebAuthenticationPresentationContextProviding, NSURLSessionTaskDelegate>
@end
@implementation Connection
- (ASPresentationAnchor)presentationAnchorForWebAuthenticationSession:(ASWebAuthenticationSession *)session {
    return NSApp.keyWindow ?: NSApp.mainWindow;
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
        willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
        completionHandler:(void (^)(NSURLRequest *))completionHandler {
    completionHandler(nil);
}
@end
static Connection *connection;

void de_account_init(void) {
    events=[NSMutableArray array];
    connection=[Connection new];
    NSURLSessionConfiguration *config=NSURLSessionConfiguration.ephemeralSessionConfiguration;
    config.HTTPShouldSetCookies=NO;
    config.HTTPCookieStorage=nil;
    config.URLCredentialStorage=nil;
    config.URLCache=nil;
    config.timeoutIntervalForRequest=20;
    client=[NSURLSession sessionWithConfiguration:config delegate:connection delegateQueue:NSOperationQueue.mainQueue];
    NSMutableDictionary *query=item().mutableCopy;
    query[(__bridge id)kSecReturnData]=@YES;
    CFTypeRef value=NULL;
    OSStatus rc=SecItemCopyMatching((__bridge CFDictionaryRef)query,&value);
    if (rc==errSecSuccess) libraryAccess=[[NSString alloc] initWithData:CFBridgingRelease(value) encoding:NSUTF8StringEncoding];
    locked=rc!=errSecSuccess && rc!=errSecItemNotFound;
    if (locked) failure(@"Unlock Keychain and reopen Dog Ear to sync.");
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note){
        (void)note;
        if(libraryAccess && !login) notify(@{@"refresh":@YES});
    }];
}

static void post(NSString *path, NSData *body, void (^done)(NSInteger,NSData *)) {
    NSURL *url=[NSURL URLWithString:[site stringByAppendingFormat:@"/api/dogear-mac/%@",path]];
    NSMutableURLRequest *req=[NSMutableURLRequest requestWithURL:url];
    req.HTTPMethod=@"POST";
    req.HTTPBody=body;
    [req setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
    if (libraryAccess) [req setValue:[@"Bearer " stringByAppendingString:libraryAccess] forHTTPHeaderField:@"Authorization"];
    NSUInteger sent=generation;
    [[client dataTaskWithRequest:req completionHandler:^(NSData *data, NSURLResponse *response, NSError *error){
        if (sent==generation && done) done(error ? 0 : [(NSHTTPURLResponse *)response statusCode],data);
    }] resume];
}

void de_sync(const char *request) {
    NSString *message=@(request);
    if (!libraryAccess) {
        notify(@{@"request":message,@"status":locked ? @0 : @401});
        return;
    }
    post(@"library",[message dataUsingEncoding:NSUTF8StringEncoding],^(NSInteger status,NSData *data){
        if (status==401) {store(nil); libraryAccess=nil;}
        NSString *reply=status==200 ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"";
        notify(@{@"request":message,@"status":@(status),@"body":reply ?: @""});
    });
}

void de_disconnect(void) {
    if (!store(nil)) {failure(@"Could not remove the sign-in from Keychain. Please unlock it and try again.");return;}
    post(@"signout",nil,nil);
    generation++;
    libraryAccess=nil;
    locked=NO;
    [events removeAllObjects];
    notify(@{@"changed":@YES});
}

static void exchange(NSURL *callback, NSString *verifier, NSString *challenge) {
    NSURLComponents *parts=[NSURLComponents componentsWithURL:callback resolvingAgainstBaseURL:NO];
    NSString *code=nil,*state=nil;
    for (NSURLQueryItem *pair in parts.queryItems) {
        if ([pair.name isEqual:@"code"]) code=pair.value;
        if ([pair.name isEqual:@"state"]) state=pair.value;
    }
    if (![parts.scheme isEqual:scheme] || parts.host || ![parts.path isEqual:@"/connect"] ||
        ![state isEqual:challenge] || code.length!=43) {failure(@"Sign-in did not match. Please start again.");return;}
    NSData *body=[NSJSONSerialization dataWithJSONObject:@{@"code":code,@"verifier":verifier} options:0 error:nil];
    post(@"connect",body,^(NSInteger status,NSData *data){
        id reply=status==200 && data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
        NSString *token=[reply isKindOfClass:NSDictionary.class] ? reply[@"access"] : nil;
        if (![token isKindOfClass:NSString.class] || token.length!=43) {
            failure(@"Could not finish sign-in. Please try again.");return;
        }
        if (!store(token)) {failure(@"Unlock Keychain and try signing in again.");return;}
        generation++;
        libraryAccess=token;
        locked=NO;
        [events removeAllObjects];
        notify(@{@"changed":@YES});
    });
}

void de_connect(void) {
    if (login) return;
    unsigned char bytes[32], hash[CC_SHA256_DIGEST_LENGTH];
    if (SecRandomCopyBytes(kSecRandomDefault,sizeof bytes,bytes)!=errSecSuccess) {
        failure(@"Could not start sign-in.");return;
    }
    NSString *verifier=encoded(bytes,sizeof bytes);
    CC_SHA256(verifier.UTF8String,(CC_LONG)verifier.length,hash);
    NSString *challenge=encoded(hash,sizeof hash);
    NSURL *start=[NSURL URLWithString:[site stringByAppendingFormat:@"/signin/dogear-mac?proof=%@",challenge]];
    login=[[ASWebAuthenticationSession alloc] initWithURL:start callbackURLScheme:scheme completionHandler:^(NSURL *url,NSError *error){
        dispatch_async(dispatch_get_main_queue(),^{
            login=nil;
            if(url) exchange(url,verifier,challenge);
            else if(error.code!=ASWebAuthenticationSessionErrorCodeCanceledLogin) failure(@"Could not open sign-in. Please try again.");
        });
    }];
    login.presentationContextProvider=connection;
    if (![login start]) {login=nil;failure(@"Could not open the sign-in window.");}
}

const char *de_event(void) {
    if (events.count==0) return NULL;
    NSMutableData *data=events.firstObject.mutableCopy;
    [events removeObjectAtIndex:0];
    [data appendBytes:"" length:1];
    lastEvent=data;
    return lastEvent.bytes;
}

// Native downloads use the same scoped library sign-in, with no cookie jar
// or redirects. The credential and account generation stay on the main queue.
NSURLSessionDataTask *de_asset(NSString *file, void (^done)(NSInteger, NSData *)) {
    if (!libraryAccess) { done(401,nil); return nil; }
    NSUInteger sent=generation;
    NSURL *url=[NSURL URLWithString:[site stringByAppendingFormat:@"/api/dogear-mac/%@",file]];
    NSMutableURLRequest *req=[NSMutableURLRequest requestWithURL:url];
    req.timeoutInterval=60;
    [req setValue:[@"Bearer " stringByAppendingString:libraryAccess] forHTTPHeaderField:@"Authorization"];
    NSURLSessionDataTask *task=[client dataTaskWithRequest:req completionHandler:^(NSData *data,NSURLResponse *response,NSError *error) {
        NSInteger status=error ? 0 : [(NSHTTPURLResponse *)response statusCode];
        if (sent!=generation) status=401;
        if (status==401 || status==403)
            failure(@"Connect to Great Friends Games in Library to download voices.");
        done(status,status==200 ? data : nil);
    }];
    [task resume];
    return task;
}

// Called only by the synthesis thread. Never wait on the UI thread.
int de_voice(const char *name, const char *destination, void *context,
             int (*progress)(void *, uint64_t)) {
    @autoreleasepool {
        dispatch_semaphore_t ready=dispatch_semaphore_create(0);
        __block int result=0;
        NSString *file=[@"voice/" stringByAppendingString:@(name)];
        NSString *path=@(destination);
        __block NSURLSessionDataTask *task;
        dispatch_sync(dispatch_get_main_queue(), ^{
            task=de_asset(file, ^(NSInteger status, NSData *data) {
                dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0), ^{
                    result=(int)status;
                    if (status==200 && ![data writeToFile:path atomically:YES]) result=0;
                    dispatch_semaphore_signal(ready);
                });
            });
        });
        // The worker owns context only until this call returns. Poll on this
        // thread so no asynchronous callback can outlive the Rust transfer.
        while (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 100*NSEC_PER_MSEC))) {
            if (!progress(context, MAX(0, task.countOfBytesReceived))) {
                [task cancel];
                dispatch_semaphore_wait(ready, DISPATCH_TIME_FOREVER);
                break;
            }
        }
        return result;
    }
}
